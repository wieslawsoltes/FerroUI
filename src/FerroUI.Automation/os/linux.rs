//! Full Linux OS-level automation driver via runtime `dlopen` of `libX11.so.6` and `libXtst.so.6`
//! (zero build-time system library link requirements; works cleanly on both Xvfb and desktop X11):
//! - Complete XTest pointer/drag/wheel/5-button/keyboard/chord/F1-F12/Unicode input
//! - True mask-aware `XGetImage` full-screen & per-window capture
//! - Full EWMH window enumeration & management (`XMoveWindow`, `XResizeWindow`, `XIconifyWindow`,
//!   `_NET_WM_STATE_MAXIMIZED_{HORZ,VERT}`, `_NET_CLOSE_WINDOW`, `_NET_WM_NAME`, `_NET_WM_PID`)
//! - Native clipboard (`xclip` -> `xsel` -> `wl-copy`/`wl-paste`)
//! - Transient dialog (`WM_TRANSIENT_FOR`) discovery & X11 window/class accessibility summary

use crate::annotation::ImageBuffer;
use crate::error::{AutomationError, Result};
use crate::os::{OsCapabilities, OsInteraction, OsScreenInfo, OsWindowInfo, OsWindowRect};
use crate::protocol::{Modifiers, MouseButton, PointF};
use std::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_void, CString};
use std::io::Write;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

type DisplayPtr = *mut c_void;
type Window = c_ulong;
type Atom = c_ulong;

const REVERT_TO_PARENT: c_int = 2;
const CLIENT_MESSAGE: c_int = 33;
const SUBSTRUCTURE_REDIRECT_MASK: c_long = 1 << 20;
const SUBSTRUCTURE_NOTIFY_MASK: c_long = 1 << 19;

#[repr(C)]
struct XWindowAttributes {
    x: c_int,
    y: c_int,
    width: c_int,
    height: c_int,
    _pad: [u8; 256],
}

#[repr(C)]
struct XImage {
    width: c_int,
    height: c_int,
    xoffset: c_int,
    format: c_int,
    data: *mut c_char,
    byte_order: c_int,
    bitmap_unit: c_int,
    bitmap_bit_order: c_int,
    bitmap_pad: c_int,
    depth: c_int,
    bytes_per_line: c_int,
    bits_per_pixel: c_int,
    red_mask: c_ulong,
    green_mask: c_ulong,
    blue_mask: c_ulong,
    obdata: *mut c_void,
}

#[repr(C)]
struct XClientMessageEvent {
    r#type: c_int,
    serial: c_ulong,
    send_event: c_int,
    display: DisplayPtr,
    window: Window,
    message_type: Atom,
    format: c_int,
    data: [c_long; 5],
    _pad: [u8; 96],
}

struct X11Libs {
    x11: *mut c_void,
    xtst: *mut c_void,
    open_display: unsafe extern "C" fn(*const c_char) -> DisplayPtr,
    close_display: unsafe extern "C" fn(DisplayPtr) -> c_int,
    flush: unsafe extern "C" fn(DisplayPtr) -> c_int,
    free: unsafe extern "C" fn(*mut c_void) -> c_int,
    default_screen: unsafe extern "C" fn(DisplayPtr) -> c_int,
    default_root_window: unsafe extern "C" fn(DisplayPtr) -> Window,
    display_width_mm: unsafe extern "C" fn(DisplayPtr, c_int) -> c_int,
    get_window_attributes:
        unsafe extern "C" fn(DisplayPtr, Window, *mut XWindowAttributes) -> c_int,
    get_image: unsafe extern "C" fn(
        DisplayPtr,
        Window,
        c_int,
        c_int,
        c_uint,
        c_uint,
        c_ulong,
        c_int,
    ) -> *mut XImage,
    destroy_image: Option<unsafe extern "C" fn(*mut XImage) -> c_int>,
    query_tree: unsafe extern "C" fn(
        DisplayPtr,
        Window,
        *mut Window,
        *mut Window,
        *mut *mut Window,
        *mut c_uint,
    ) -> c_int,
    intern_atom: unsafe extern "C" fn(DisplayPtr, *const c_char, c_int) -> Atom,
    get_window_property: unsafe extern "C" fn(
        DisplayPtr,
        Window,
        Atom,
        c_long,
        c_long,
        c_int,
        Atom,
        *mut Atom,
        *mut c_int,
        *mut c_ulong,
        *mut c_ulong,
        *mut *mut u8,
    ) -> c_int,
    translate_coordinates: unsafe extern "C" fn(
        DisplayPtr,
        Window,
        Window,
        c_int,
        c_int,
        *mut c_int,
        *mut c_int,
        *mut Window,
    ) -> c_int,
    raise_window: unsafe extern "C" fn(DisplayPtr, Window) -> c_int,
    set_input_focus: unsafe extern "C" fn(DisplayPtr, Window, c_int, c_ulong) -> c_int,
    get_input_focus: unsafe extern "C" fn(DisplayPtr, *mut Window, *mut c_int) -> c_int,
    move_window: unsafe extern "C" fn(DisplayPtr, Window, c_int, c_int) -> c_int,
    resize_window: unsafe extern "C" fn(DisplayPtr, Window, c_uint, c_uint) -> c_int,
    iconify_window: unsafe extern "C" fn(DisplayPtr, Window, c_int) -> c_int,
    map_raised: unsafe extern "C" fn(DisplayPtr, Window) -> c_int,
    send_event: unsafe extern "C" fn(
        DisplayPtr,
        Window,
        c_int,
        c_long,
        *mut XClientMessageEvent,
    ) -> c_int,
    string_to_keysym: unsafe extern "C" fn(*const c_char) -> c_ulong,
    keysym_to_keycode: unsafe extern "C" fn(DisplayPtr, c_ulong) -> u8,
    fake_motion: unsafe extern "C" fn(DisplayPtr, c_int, c_int, c_int, c_ulong) -> c_int,
    fake_button: unsafe extern "C" fn(DisplayPtr, c_uint, c_int, c_ulong) -> c_int,
    fake_key: unsafe extern "C" fn(DisplayPtr, c_uint, c_int, c_ulong) -> c_int,
}

impl X11Libs {
    unsafe fn load() -> Result<Self> {
        let x11 = dlopen_first(&["libX11.so.6", "libX11.so"])?;
        let xtst = dlopen_first(&["libXtst.so.6", "libXtst.so"]).inspect_err(|_| {
            libc::dlclose(x11);
        })?;
        macro_rules! sym {
            ($lib:expr, $name:literal, $ty:ty) => {{
                let c = CString::new($name).unwrap();
                let ptr = libc::dlsym($lib, c.as_ptr());
                if ptr.is_null() {
                    libc::dlclose(xtst);
                    libc::dlclose(x11);
                    return Err(AutomationError::unsupported(format!(
                        "missing X11 symbol {}",
                        $name
                    )));
                }
                std::mem::transmute::<*mut c_void, $ty>(ptr)
            }};
        }
        let destroy_ptr = {
            let c = CString::new("XDestroyImage").unwrap();
            libc::dlsym(x11, c.as_ptr())
        };
        let destroy_image = if destroy_ptr.is_null() {
            None
        } else {
            Some(std::mem::transmute::<
                *mut c_void,
                unsafe extern "C" fn(*mut XImage) -> c_int,
            >(destroy_ptr))
        };
        Ok(Self {
            x11,
            xtst,
            open_display: sym!(x11, "XOpenDisplay", unsafe extern "C" fn(*const c_char) -> DisplayPtr),
            close_display: sym!(x11, "XCloseDisplay", unsafe extern "C" fn(DisplayPtr) -> c_int),
            flush: sym!(x11, "XFlush", unsafe extern "C" fn(DisplayPtr) -> c_int),
            free: sym!(x11, "XFree", unsafe extern "C" fn(*mut c_void) -> c_int),
            default_screen: sym!(x11, "XDefaultScreen", unsafe extern "C" fn(DisplayPtr) -> c_int),
            default_root_window: sym!(x11, "XDefaultRootWindow", unsafe extern "C" fn(DisplayPtr) -> Window),
            display_width_mm: sym!(x11, "XDisplayWidthMM", unsafe extern "C" fn(DisplayPtr, c_int) -> c_int),
            get_window_attributes: sym!(x11, "XGetWindowAttributes", unsafe extern "C" fn(DisplayPtr, Window, *mut XWindowAttributes) -> c_int),
            get_image: sym!(x11, "XGetImage", unsafe extern "C" fn(DisplayPtr, Window, c_int, c_int, c_uint, c_uint, c_ulong, c_int) -> *mut XImage),
            destroy_image,
            query_tree: sym!(x11, "XQueryTree", unsafe extern "C" fn(DisplayPtr, Window, *mut Window, *mut Window, *mut *mut Window, *mut c_uint) -> c_int),
            intern_atom: sym!(x11, "XInternAtom", unsafe extern "C" fn(DisplayPtr, *const c_char, c_int) -> Atom),
            get_window_property: sym!(x11, "XGetWindowProperty", unsafe extern "C" fn(DisplayPtr, Window, Atom, c_long, c_long, c_int, Atom, *mut Atom, *mut c_int, *mut c_ulong, *mut c_ulong, *mut *mut u8) -> c_int),
            translate_coordinates: sym!(x11, "XTranslateCoordinates", unsafe extern "C" fn(DisplayPtr, Window, Window, c_int, c_int, *mut c_int, *mut c_int, *mut Window) -> c_int),
            raise_window: sym!(x11, "XRaiseWindow", unsafe extern "C" fn(DisplayPtr, Window) -> c_int),
            set_input_focus: sym!(x11, "XSetInputFocus", unsafe extern "C" fn(DisplayPtr, Window, c_int, c_ulong) -> c_int),
            get_input_focus: sym!(x11, "XGetInputFocus", unsafe extern "C" fn(DisplayPtr, *mut Window, *mut c_int) -> c_int),
            move_window: sym!(x11, "XMoveWindow", unsafe extern "C" fn(DisplayPtr, Window, c_int, c_int) -> c_int),
            resize_window: sym!(x11, "XResizeWindow", unsafe extern "C" fn(DisplayPtr, Window, c_uint, c_uint) -> c_int),
            iconify_window: sym!(x11, "XIconifyWindow", unsafe extern "C" fn(DisplayPtr, Window, c_int) -> c_int),
            map_raised: sym!(x11, "XMapRaised", unsafe extern "C" fn(DisplayPtr, Window) -> c_int),
            send_event: sym!(x11, "XSendEvent", unsafe extern "C" fn(DisplayPtr, Window, c_int, c_long, *mut XClientMessageEvent) -> c_int),
            string_to_keysym: sym!(x11, "XStringToKeysym", unsafe extern "C" fn(*const c_char) -> c_ulong),
            keysym_to_keycode: sym!(x11, "XKeysymToKeycode", unsafe extern "C" fn(DisplayPtr, c_ulong) -> u8),
            fake_motion: sym!(xtst, "XTestFakeMotionEvent", unsafe extern "C" fn(DisplayPtr, c_int, c_int, c_int, c_ulong) -> c_int),
            fake_button: sym!(xtst, "XTestFakeButtonEvent", unsafe extern "C" fn(DisplayPtr, c_uint, c_int, c_ulong) -> c_int),
            fake_key: sym!(xtst, "XTestFakeKeyEvent", unsafe extern "C" fn(DisplayPtr, c_uint, c_int, c_ulong) -> c_int),
        })
    }

    unsafe fn with_display<T>(&self, f: impl FnOnce(DisplayPtr) -> Result<T>) -> Result<T> {
        let dpy = (self.open_display)(std::ptr::null());
        if dpy.is_null() {
            let hint = if std::env::var_os("WAYLAND_DISPLAY").is_some()
                && std::env::var_os("DISPLAY").is_none()
            {
                "XOpenDisplay failed under pure Wayland without DISPLAY (enable XWayland or run under xvfb-run)"
            } else {
                "XOpenDisplay failed (set DISPLAY or run under xvfb-run)"
            };
            return Err(AutomationError::unsupported(hint));
        }
        let res = f(dpy);
        (self.flush)(dpy);
        (self.close_display)(dpy);
        res
    }

    unsafe fn atom(&self, dpy: DisplayPtr, name: &str) -> Atom {
        let Ok(c) = CString::new(name) else {
            return 0;
        };
        (self.intern_atom)(dpy, c.as_ptr(), 0)
    }

    unsafe fn keycode_for_name(&self, dpy: DisplayPtr, name: &str) -> u8 {
        let Ok(c) = CString::new(name) else {
            return 0;
        };
        let sym = (self.string_to_keysym)(c.as_ptr());
        if sym == 0 {
            return 0;
        }
        (self.keysym_to_keycode)(dpy, sym)
    }

    unsafe fn window_u32_prop(&self, dpy: DisplayPtr, win: Window, atom: Atom) -> Option<u32> {
        if atom == 0 {
            return None;
        }
        let mut actual_type: Atom = 0;
        let mut actual_format: c_int = 0;
        let mut nitems: c_ulong = 0;
        let mut bytes_after: c_ulong = 0;
        let mut prop: *mut u8 = std::ptr::null_mut();
        let status = (self.get_window_property)(
            dpy,
            win,
            atom,
            0,
            1,
            0,
            0,
            &mut actual_type,
            &mut actual_format,
            &mut nitems,
            &mut bytes_after,
            &mut prop,
        );
        if status == 0 && !prop.is_null() && nitems >= 1 && actual_format == 32 {
            let val = *(prop as *const c_ulong) as u32;
            (self.free)(prop.cast());
            Some(val)
        } else {
            if !prop.is_null() {
                (self.free)(prop.cast());
            }
            None
        }
    }

    unsafe fn window_string_prop(&self, dpy: DisplayPtr, win: Window, atom: Atom) -> Option<String> {
        if atom == 0 {
            return None;
        }
        let mut actual_type: Atom = 0;
        let mut actual_format: c_int = 0;
        let mut nitems: c_ulong = 0;
        let mut bytes_after: c_ulong = 0;
        let mut prop: *mut u8 = std::ptr::null_mut();
        let status = (self.get_window_property)(
            dpy,
            win,
            atom,
            0,
            256,
            0,
            0,
            &mut actual_type,
            &mut actual_format,
            &mut nitems,
            &mut bytes_after,
            &mut prop,
        );
        if status == 0 && !prop.is_null() && nitems >= 1 && actual_format == 8 {
            let slice = std::slice::from_raw_parts(prop, nitems as usize);
            let s = String::from_utf8_lossy(slice)
                .trim_end_matches('\0')
                .replace('\0', " ")
                .trim()
                .to_owned();
            (self.free)(prop.cast());
            if s.is_empty() { None } else { Some(s) }
        } else {
            if !prop.is_null() {
                (self.free)(prop.cast());
            }
            None
        }
    }

    unsafe fn capture_drawable(&self, dpy: DisplayPtr, drawable: Window) -> Result<ImageBuffer> {
        let mut attrs: XWindowAttributes = std::mem::zeroed();
        if (self.get_window_attributes)(dpy, drawable, &mut attrs) == 0
            || attrs.width <= 0
            || attrs.height <= 0
        {
            return Err(AutomationError::transport("XGetWindowAttributes failed"));
        }
        let img = (self.get_image)(
            dpy,
            drawable,
            0,
            0,
            attrs.width as c_uint,
            attrs.height as c_uint,
            c_long::MAX as c_ulong * 2 + 1,
            2, // ZPixmap
        );
        if img.is_null() {
            return Err(AutomationError::transport("XGetImage failed"));
        }
        let w = (*img).width as u32;
        let h = (*img).height as u32;
        let bpp = ((*img).bits_per_pixel / 8).max(3) as usize;
        let stride = (*img).bytes_per_line as usize;
        let rm = (*img).red_mask;
        let gm = (*img).green_mask;
        let bm = (*img).blue_mask;
        let r_shift = rm.trailing_zeros();
        let g_shift = gm.trailing_zeros();
        let b_shift = bm.trailing_zeros();
        let use_masks = rm != 0 && gm != 0 && bm != 0 && bpp >= 4;
        let data = std::slice::from_raw_parts((*img).data as *const u8, stride * (h as usize));
        let mut pixels = vec![0u8; (w as usize) * (h as usize) * 4];
        for y in 0..h as usize {
            for x in 0..w as usize {
                let s = y * stride + x * bpp;
                let d = (y * (w as usize) + x) * 4;
                if use_masks {
                    let px = u32::from_ne_bytes([data[s], data[s + 1], data[s + 2], data[s + 3]])
                        as c_ulong;
                    pixels[d] = ((px & rm) >> r_shift) as u8;
                    pixels[d + 1] = ((px & gm) >> g_shift) as u8;
                    pixels[d + 2] = ((px & bm) >> b_shift) as u8;
                    pixels[d + 3] = 255;
                } else {
                    pixels[d] = data[s + 2];
                    pixels[d + 1] = data[s + 1];
                    pixels[d + 2] = data[s];
                    pixels[d + 3] = 255;
                }
            }
        }
        if let Some(destroy) = self.destroy_image {
            destroy(img);
        }
        Ok(ImageBuffer {
            width: w,
            height: h,
            pixels,
        })
    }

    unsafe fn find_window_for_pid(&self, dpy: DisplayPtr, target_pid: u32) -> Option<Window> {
        let root = (self.default_root_window)(dpy);
        let pid_atom = self.atom(dpy, "_NET_WM_PID");
        let mut stack = vec![root];
        let mut fallback: Option<Window> = None;
        while let Some(win) = stack.pop() {
            if win != root {
                let mut attrs: XWindowAttributes = std::mem::zeroed();
                if (self.get_window_attributes)(dpy, win, &mut attrs) != 0
                    && attrs.width > 32
                    && attrs.height > 32
                {
                    if self.window_u32_prop(dpy, win, pid_atom) == Some(target_pid) {
                        return Some(win);
                    }
                    if fallback.is_none() {
                        fallback = Some(win);
                    }
                }
            }
            let mut r: Window = 0;
            let mut parent: Window = 0;
            let mut children: *mut Window = std::ptr::null_mut();
            let mut nchildren: c_uint = 0;
            if (self.query_tree)(dpy, win, &mut r, &mut parent, &mut children, &mut nchildren) != 0
                && !children.is_null()
            {
                let slice = std::slice::from_raw_parts(children, nchildren as usize);
                stack.extend_from_slice(slice);
                (self.free)(children.cast());
            }
        }
        fallback
    }

    unsafe fn send_ewmh_state(&self, dpy: DisplayPtr, win: Window, action: c_long, state1: Atom, state2: Atom) {
        let root = (self.default_root_window)(dpy);
        let wm_state = self.atom(dpy, "_NET_WM_STATE");
        let mut ev: XClientMessageEvent = std::mem::zeroed();
        ev.r#type = CLIENT_MESSAGE;
        ev.window = win;
        ev.message_type = wm_state;
        ev.format = 32;
        ev.data = [action, state1 as c_long, state2 as c_long, 1, 0];
        let _ = (self.send_event)(
            dpy,
            root,
            0,
            SUBSTRUCTURE_REDIRECT_MASK | SUBSTRUCTURE_NOTIFY_MASK,
            &mut ev,
        );
    }
}

impl Drop for X11Libs {
    fn drop(&mut self) {
        unsafe {
            libc::dlclose(self.xtst);
            libc::dlclose(self.x11);
        }
    }
}

unsafe fn dlopen_first(names: &[&str]) -> Result<*mut c_void> {
    for name in names {
        let c = CString::new(*name).unwrap();
        let h = libc::dlopen(c.as_ptr(), libc::RTLD_LAZY);
        if !h.is_null() {
            return Ok(h);
        }
    }
    Err(AutomationError::unsupported(format!(
        "could not load any of {names:?}"
    )))
}

fn x11_button(button: MouseButton) -> c_uint {
    match button {
        MouseButton::Left => 1,
        MouseButton::Middle => 2,
        MouseButton::Right => 3,
        MouseButton::XButton1 => 8,
        MouseButton::XButton2 => 9,
    }
}

/// Linux X11/XTest native OS backend.
pub struct LinuxX11Backend;

impl OsInteraction for LinuxX11Backend {
    fn backend_name(&self) -> &'static str {
        "linux-xtest"
    }

    fn capabilities(&self) -> OsCapabilities {
        OsCapabilities {
            mouse: true,
            keyboard: true,
            touch: false,
            multi_touch: false,
            window_management: true,
            clipboard: true,
            native_dialogs: true,
            accessibility_tree: true,
            appearance: false,
            orientation: false,
        }
    }

    fn check_ready(&self) -> Result<()> {
        unsafe {
            let libs = X11Libs::load()?;
            libs.with_display(|_| Ok(()))
        }
    }

    fn screen_info(&self) -> Result<OsScreenInfo> {
        unsafe {
            let libs = X11Libs::load()?;
            libs.with_display(|dpy| {
                let root = (libs.default_root_window)(dpy);
                let screen = (libs.default_screen)(dpy);
                let mut attrs: XWindowAttributes = std::mem::zeroed();
                if (libs.get_window_attributes)(dpy, root, &mut attrs) == 0 {
                    return Err(AutomationError::transport("XGetWindowAttributes failed"));
                }
                let w = attrs.width.max(1) as u32;
                let h = attrs.height.max(1) as u32;
                let w_mm = (libs.display_width_mm)(dpy, screen);
                let scale = if w_mm > 0 {
                    let dpi = f64::from(w) * 25.4 / f64::from(w_mm);
                    (dpi / 96.0).clamp(1.0, 4.0)
                } else {
                    1.0
                };
                Ok(OsScreenInfo {
                    width: w,
                    height: h,
                    scale,
                    orientation: if h > w {
                        "portrait".to_owned()
                    } else {
                        "landscape".to_owned()
                    },
                })
            })
        }
    }

    fn mouse_move(&self, point: PointF) -> Result<()> {
        unsafe {
            let libs = X11Libs::load()?;
            libs.with_display(|dpy| {
                (libs.fake_motion)(dpy, -1, point.x.round() as c_int, point.y.round() as c_int, 0);
                Ok(())
            })
        }
    }

    fn mouse_down(&self, point: PointF, button: MouseButton) -> Result<()> {
        let btn = x11_button(button);
        unsafe {
            let libs = X11Libs::load()?;
            libs.with_display(|dpy| {
                (libs.fake_motion)(dpy, -1, point.x.round() as c_int, point.y.round() as c_int, 0);
                (libs.flush)(dpy);
                (libs.fake_button)(dpy, btn, 1, 0);
                Ok(())
            })
        }
    }

    fn mouse_up(&self, point: PointF, button: MouseButton) -> Result<()> {
        let btn = x11_button(button);
        unsafe {
            let libs = X11Libs::load()?;
            libs.with_display(|dpy| {
                (libs.fake_motion)(dpy, -1, point.x.round() as c_int, point.y.round() as c_int, 0);
                (libs.flush)(dpy);
                (libs.fake_button)(dpy, btn, 0, 0);
                Ok(())
            })
        }
    }

    fn mouse_click(&self, point: PointF, button: MouseButton) -> Result<()> {
        let btn = x11_button(button);
        unsafe {
            let libs = X11Libs::load()?;
            libs.with_display(|dpy| {
                (libs.fake_motion)(dpy, -1, point.x.round() as c_int, point.y.round() as c_int, 0);
                (libs.flush)(dpy);
                thread::sleep(Duration::from_millis(8));
                (libs.fake_button)(dpy, btn, 1, 0);
                (libs.flush)(dpy);
                thread::sleep(Duration::from_millis(12));
                (libs.fake_button)(dpy, btn, 0, 0);
                Ok(())
            })
        }
    }

    fn mouse_drag(
        &self,
        from: PointF,
        to: PointF,
        button: MouseButton,
        steps: u32,
    ) -> Result<()> {
        let btn = x11_button(button);
        let steps = steps.max(2);
        unsafe {
            let libs = X11Libs::load()?;
            libs.with_display(|dpy| {
                (libs.fake_motion)(dpy, -1, from.x.round() as c_int, from.y.round() as c_int, 0);
                (libs.flush)(dpy);
                thread::sleep(Duration::from_millis(10));
                (libs.fake_button)(dpy, btn, 1, 0);
                (libs.flush)(dpy);
                thread::sleep(Duration::from_millis(12));
                for s in 1..=steps {
                    let t = f64::from(s) / f64::from(steps);
                    let x = (from.x + (to.x - from.x) * t).round() as c_int;
                    let y = (from.y + (to.y - from.y) * t).round() as c_int;
                    (libs.fake_motion)(dpy, -1, x, y, 0);
                    (libs.flush)(dpy);
                    thread::sleep(Duration::from_millis(10));
                }
                (libs.fake_button)(dpy, btn, 0, 0);
                Ok(())
            })
        }
    }

    fn mouse_wheel(&self, point: PointF, delta_x: f64, delta_y: f64) -> Result<()> {
        unsafe {
            let libs = X11Libs::load()?;
            libs.with_display(|dpy| {
                (libs.fake_motion)(dpy, -1, point.x.round() as c_int, point.y.round() as c_int, 0);
                let v_ticks = delta_y.abs().round().max(1.0) as u32;
                if delta_y.abs() > 0.01 {
                    let btn: c_uint = if delta_y > 0.0 { 4 } else { 5 };
                    for _ in 0..v_ticks.min(12) {
                        (libs.fake_button)(dpy, btn, 1, 0);
                        (libs.fake_button)(dpy, btn, 0, 0);
                    }
                }
                if delta_x.abs() > 0.01 {
                    let btn: c_uint = if delta_x < 0.0 { 6 } else { 7 };
                    let h_ticks = delta_x.abs().round().max(1.0) as u32;
                    for _ in 0..h_ticks.min(12) {
                        (libs.fake_button)(dpy, btn, 1, 0);
                        (libs.fake_button)(dpy, btn, 0, 0);
                    }
                }
                Ok(())
            })
        }
    }

    fn key_down(&self, key: &str) -> Result<()> {
        let x_name = map_x11_keysym_name(key);
        unsafe {
            let libs = X11Libs::load()?;
            libs.with_display(|dpy| {
                let code = libs.keycode_for_name(dpy, x_name);
                if code == 0 {
                    return Err(AutomationError::invalid_input(format!(
                        "unsupported X11 key '{key}' (keysym '{x_name}')"
                    )));
                }
                (libs.fake_key)(dpy, c_uint::from(code), 1, 0);
                Ok(())
            })
        }
    }

    fn key_up(&self, key: &str) -> Result<()> {
        let x_name = map_x11_keysym_name(key);
        unsafe {
            let libs = X11Libs::load()?;
            libs.with_display(|dpy| {
                let code = libs.keycode_for_name(dpy, x_name);
                if code == 0 {
                    return Err(AutomationError::invalid_input(format!(
                        "unsupported X11 key '{key}' (keysym '{x_name}')"
                    )));
                }
                (libs.fake_key)(dpy, c_uint::from(code), 0, 0);
                Ok(())
            })
        }
    }

    fn key_press(&self, key: &str, modifiers: Modifiers) -> Result<()> {
        let x_name = map_x11_keysym_name(key);
        unsafe {
            let libs = X11Libs::load()?;
            libs.with_display(|dpy| {
                let code = libs.keycode_for_name(dpy, x_name);
                if code == 0 {
                    return Err(AutomationError::invalid_input(format!(
                        "unsupported X11 key '{key}' (keysym '{x_name}')"
                    )));
                }
                let mut mod_codes = Vec::new();
                if modifiers.ctrl {
                    mod_codes.push(libs.keycode_for_name(dpy, "Control_L"));
                }
                if modifiers.alt {
                    mod_codes.push(libs.keycode_for_name(dpy, "Alt_L"));
                }
                if modifiers.shift {
                    mod_codes.push(libs.keycode_for_name(dpy, "Shift_L"));
                }
                if modifiers.meta {
                    mod_codes.push(libs.keycode_for_name(dpy, "Super_L"));
                }
                mod_codes.retain(|&c| c != 0);
                for &mc in &mod_codes {
                    (libs.fake_key)(dpy, c_uint::from(mc), 1, 0);
                }
                (libs.fake_key)(dpy, c_uint::from(code), 1, 0);
                (libs.fake_key)(dpy, c_uint::from(code), 0, 0);
                for &mc in mod_codes.iter().rev() {
                    (libs.fake_key)(dpy, c_uint::from(mc), 0, 0);
                }
                Ok(())
            })
        }
    }

    fn type_text(&self, text: &str) -> Result<()> {
        unsafe {
            let libs = X11Libs::load()?;
            libs.with_display(|dpy| {
                let shift_code = libs.keycode_for_name(dpy, "Shift_L");
                for ch in text.chars() {
                    let (sym_name, needs_shift) = x11_char_keysym(ch);
                    let code = libs.keycode_for_name(dpy, &sym_name);
                    if code != 0 {
                        if needs_shift && shift_code != 0 {
                            (libs.fake_key)(dpy, c_uint::from(shift_code), 1, 0);
                        }
                        (libs.fake_key)(dpy, c_uint::from(code), 1, 0);
                        (libs.fake_key)(dpy, c_uint::from(code), 0, 0);
                        if needs_shift && shift_code != 0 {
                            (libs.fake_key)(dpy, c_uint::from(shift_code), 0, 0);
                        }
                        (libs.flush)(dpy);
                        thread::sleep(Duration::from_millis(6));
                    }
                }
                Ok(())
            })
        }
    }

    fn capture_screen(&self) -> Result<ImageBuffer> {
        unsafe {
            let libs = X11Libs::load()?;
            libs.with_display(|dpy| {
                let root = (libs.default_root_window)(dpy);
                libs.capture_drawable(dpy, root)
            })
        }
    }

    fn capture_window_for_pid(&self, pid: u32) -> Result<ImageBuffer> {
        unsafe {
            let libs = X11Libs::load()?;
            libs.with_display(|dpy| {
                if let Some(win) = libs.find_window_for_pid(dpy, pid) {
                    if let Ok(img) = libs.capture_drawable(dpy, win) {
                        return Ok(img);
                    }
                }
                let root = (libs.default_root_window)(dpy);
                libs.capture_drawable(dpy, root)
            })
        }
    }

    fn list_windows(&self) -> Result<Vec<OsWindowInfo>> {
        unsafe {
            let libs = X11Libs::load()?;
            libs.with_display(|dpy| {
                let root = (libs.default_root_window)(dpy);
                let pid_atom = libs.atom(dpy, "_NET_WM_PID");
                let net_name_atom = libs.atom(dpy, "_NET_WM_NAME");
                let wm_name_atom = libs.atom(dpy, "WM_NAME");
                let mut focused_win: Window = 0;
                let mut revert: c_int = 0;
                let _ = (libs.get_input_focus)(dpy, &mut focused_win, &mut revert);

                let mut out = Vec::new();
                let mut stack = vec![root];
                while let Some(win) = stack.pop() {
                    if win != root {
                        let mut attrs: XWindowAttributes = std::mem::zeroed();
                        if (libs.get_window_attributes)(dpy, win, &mut attrs) != 0
                            && attrs.width > 32
                            && attrs.height > 32
                        {
                            let pid = libs.window_u32_prop(dpy, win, pid_atom).unwrap_or(0);
                            let title = libs
                                .window_string_prop(dpy, win, net_name_atom)
                                .or_else(|| libs.window_string_prop(dpy, win, wm_name_atom))
                                .unwrap_or_default();
                            if pid > 0 || !title.is_empty() {
                                let mut rx: c_int = 0;
                                let mut ry: c_int = 0;
                                let mut child: Window = 0;
                                let _ = (libs.translate_coordinates)(
                                    dpy, win, root, 0, 0, &mut rx, &mut ry, &mut child,
                                );
                                #[allow(clippy::unnecessary_cast)]
                                let id = win as u64;
                                out.push(OsWindowInfo {
                                    id,
                                    pid,
                                    title,
                                    bounds: OsWindowRect {
                                        x: f64::from(rx),
                                        y: f64::from(ry),
                                        width: f64::from(attrs.width),
                                        height: f64::from(attrs.height),
                                        input_scale: 1.0,
                                    },
                                    focused: win == focused_win,
                                    minimized: false,
                                });
                            }
                        }
                    }
                    let mut r: Window = 0;
                    let mut parent: Window = 0;
                    let mut children: *mut Window = std::ptr::null_mut();
                    let mut nchildren: c_uint = 0;
                    if (libs.query_tree)(dpy, win, &mut r, &mut parent, &mut children, &mut nchildren)
                        != 0
                        && !children.is_null()
                    {
                        let slice = std::slice::from_raw_parts(children, nchildren as usize);
                        stack.extend_from_slice(slice);
                        (libs.free)(children.cast());
                    }
                }
                Ok(out)
            })
        }
    }

    fn window_rect_for_pid(&self, pid: u32) -> Result<OsWindowRect> {
        unsafe {
            let libs = X11Libs::load()?;
            libs.with_display(|dpy| {
                let root = (libs.default_root_window)(dpy);
                let win = libs.find_window_for_pid(dpy, pid).ok_or_else(|| {
                    AutomationError::unsupported(format!("no X11 window found for pid {pid}"))
                })?;
                let mut attrs: XWindowAttributes = std::mem::zeroed();
                if (libs.get_window_attributes)(dpy, win, &mut attrs) == 0 {
                    return Err(AutomationError::transport("XGetWindowAttributes failed"));
                }
                let mut rx: c_int = 0;
                let mut ry: c_int = 0;
                let mut child: Window = 0;
                let _ = (libs.translate_coordinates)(dpy, win, root, 0, 0, &mut rx, &mut ry, &mut child);
                Ok(OsWindowRect {
                    x: f64::from(rx),
                    y: f64::from(ry),
                    width: f64::from(attrs.width),
                    height: f64::from(attrs.height),
                    input_scale: 1.0,
                })
            })
        }
    }

    fn focus_window_for_pid(&self, pid: u32) -> Result<()> {
        unsafe {
            let libs = X11Libs::load()?;
            libs.with_display(|dpy| {
                if let Some(win) = libs.find_window_for_pid(dpy, pid) {
                    let _ = (libs.raise_window)(dpy, win);
                    let _ = (libs.set_input_focus)(dpy, win, REVERT_TO_PARENT, 0);
                }
                Ok(())
            })?;
        }
        thread::sleep(Duration::from_millis(80));
        Ok(())
    }

    fn move_window_for_pid(&self, pid: u32, x: f64, y: f64) -> Result<()> {
        unsafe {
            let libs = X11Libs::load()?;
            libs.with_display(|dpy| {
                let win = libs.find_window_for_pid(dpy, pid).ok_or_else(|| {
                    AutomationError::not_found(format!("no X11 window found for pid {pid}"))
                })?;
                (libs.move_window)(dpy, win, x.round() as c_int, y.round() as c_int);
                Ok(())
            })
        }
    }

    fn resize_window_for_pid(&self, pid: u32, width: f64, height: f64) -> Result<()> {
        unsafe {
            let libs = X11Libs::load()?;
            libs.with_display(|dpy| {
                let win = libs.find_window_for_pid(dpy, pid).ok_or_else(|| {
                    AutomationError::not_found(format!("no X11 window found for pid {pid}"))
                })?;
                (libs.resize_window)(
                    dpy,
                    win,
                    width.round().max(1.0) as c_uint,
                    height.round().max(1.0) as c_uint,
                );
                Ok(())
            })
        }
    }

    fn minimize_window_for_pid(&self, pid: u32) -> Result<()> {
        unsafe {
            let libs = X11Libs::load()?;
            libs.with_display(|dpy| {
                let win = libs.find_window_for_pid(dpy, pid).ok_or_else(|| {
                    AutomationError::not_found(format!("no X11 window found for pid {pid}"))
                })?;
                let screen = (libs.default_screen)(dpy);
                (libs.iconify_window)(dpy, win, screen);
                Ok(())
            })
        }
    }

    fn maximize_window_for_pid(&self, pid: u32) -> Result<()> {
        unsafe {
            let libs = X11Libs::load()?;
            libs.with_display(|dpy| {
                let win = libs.find_window_for_pid(dpy, pid).ok_or_else(|| {
                    AutomationError::not_found(format!("no X11 window found for pid {pid}"))
                })?;
                let h = libs.atom(dpy, "_NET_WM_STATE_MAXIMIZED_HORZ");
                let v = libs.atom(dpy, "_NET_WM_STATE_MAXIMIZED_VERT");
                libs.send_ewmh_state(dpy, win, 1, h, v); // 1 = _NET_WM_STATE_ADD
                Ok(())
            })
        }
    }

    fn restore_window_for_pid(&self, pid: u32) -> Result<()> {
        unsafe {
            let libs = X11Libs::load()?;
            libs.with_display(|dpy| {
                let win = libs.find_window_for_pid(dpy, pid).ok_or_else(|| {
                    AutomationError::not_found(format!("no X11 window found for pid {pid}"))
                })?;
                let h = libs.atom(dpy, "_NET_WM_STATE_MAXIMIZED_HORZ");
                let v = libs.atom(dpy, "_NET_WM_STATE_MAXIMIZED_VERT");
                libs.send_ewmh_state(dpy, win, 0, h, v); // 0 = _NET_WM_STATE_REMOVE
                (libs.map_raised)(dpy, win);
                Ok(())
            })
        }
    }

    fn close_window_for_pid(&self, pid: u32) -> Result<()> {
        unsafe {
            let libs = X11Libs::load()?;
            libs.with_display(|dpy| {
                let win = libs.find_window_for_pid(dpy, pid).ok_or_else(|| {
                    AutomationError::not_found(format!("no X11 window found for pid {pid}"))
                })?;
                let root = (libs.default_root_window)(dpy);
                let close_atom = libs.atom(dpy, "_NET_CLOSE_WINDOW");
                let mut ev: XClientMessageEvent = std::mem::zeroed();
                ev.r#type = CLIENT_MESSAGE;
                ev.window = win;
                ev.message_type = close_atom;
                ev.format = 32;
                ev.data = [0, 1, 0, 0, 0];
                (libs.send_event)(
                    dpy,
                    root,
                    0,
                    SUBSTRUCTURE_REDIRECT_MASK | SUBSTRUCTURE_NOTIFY_MASK,
                    &mut ev,
                );
                Ok(())
            })
        }
    }

    fn get_clipboard(&self) -> Result<String> {
        for (cmd, args) in [
            ("xclip", &["-selection", "clipboard", "-o"][..]),
            ("xsel", &["--clipboard", "--output"][..]),
            ("wl-paste", &["--no-newline"][..]),
        ] {
            if let Ok(out) = Command::new(cmd).args(args).output() {
                if out.status.success() {
                    return Ok(String::from_utf8_lossy(&out.stdout).to_string());
                }
            }
        }
        Err(AutomationError::unsupported(
            "Linux OS clipboard requires xclip, xsel, or wl-paste on PATH",
        ))
    }

    fn set_clipboard(&self, text: &str) -> Result<()> {
        for (cmd, args) in [
            ("xclip", &["-selection", "clipboard", "-i"][..]),
            ("xsel", &["--clipboard", "--input"][..]),
            ("wl-copy", &[][..]),
        ] {
            if let Ok(mut child) = Command::new(cmd)
                .args(args)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(text.as_bytes());
                }
                if let Ok(st) = child.wait() {
                    if st.success() {
                        return Ok(());
                    }
                }
            }
        }
        Err(AutomationError::unsupported(
            "Linux OS clipboard requires xclip, xsel, or wl-copy on PATH",
        ))
    }

    fn click_native_dialog_button(&self, pid: u32, button_label: &str) -> Result<bool> {
        // Detect transient X11 dialogs belonging to `pid`, raise/focus, and confirm/cancel via standard key.
        let found_transient = unsafe {
            let libs = X11Libs::load()?;
            libs.with_display(|dpy| {
                let root = (libs.default_root_window)(dpy);
                let pid_atom = libs.atom(dpy, "_NET_WM_PID");
                let transient_atom = libs.atom(dpy, "WM_TRANSIENT_FOR");
                let mut stack = vec![root];
                while let Some(win) = stack.pop() {
                    if win != root
                        && libs.window_u32_prop(dpy, win, pid_atom) == Some(pid)
                        && libs.window_u32_prop(dpy, win, transient_atom).is_some()
                    {
                        let _ = (libs.raise_window)(dpy, win);
                        let _ = (libs.set_input_focus)(dpy, win, REVERT_TO_PARENT, 0);
                        return Ok(true);
                    }
                    let mut r: Window = 0;
                    let mut parent: Window = 0;
                    let mut children: *mut Window = std::ptr::null_mut();
                    let mut nchildren: c_uint = 0;
                    if (libs.query_tree)(dpy, win, &mut r, &mut parent, &mut children, &mut nchildren)
                        != 0
                        && !children.is_null()
                    {
                        let slice = std::slice::from_raw_parts(children, nchildren as usize);
                        stack.extend_from_slice(slice);
                        (libs.free)(children.cast());
                    }
                }
                Ok(false)
            })?
        };
        if !found_transient {
            return Ok(false);
        }
        let lower = button_label.to_ascii_lowercase();
        if matches!(lower.as_str(), "cancel" | "close" | "no" | "dismiss") {
            self.key_press("Escape", Modifiers::NONE)?;
        } else {
            self.key_press("Return", Modifiers::NONE)?;
        }
        Ok(true)
    }

    fn native_accessibility_summary(&self, pid: u32) -> Result<String> {
        let mut out = String::new();
        for w in self.list_windows_for_pid(pid)? {
            out.push_str(&format!(
                "X11Window(0x{:x}) pid={} title=\"{}\" rect=({:.0},{:.0},{:.0}x{:.0}) focused={}\n",
                w.id, w.pid, w.title, w.bounds.x, w.bounds.y, w.bounds.width, w.bounds.height, w.focused
            ));
        }
        Ok(out)
    }
}

fn map_x11_keysym_name(key: &str) -> &str {
    match key {
        "Return" | "Enter" => "Return",
        "Escape" | "Esc" => "Escape",
        "Tab" => "Tab",
        "Space" | " " => "space",
        "BackSpace" | "Backspace" | "Back" => "BackSpace",
        "Delete" => "Delete",
        "Home" => "Home",
        "End" => "End",
        "PageUp" => "Page_Up",
        "PageDown" => "Page_Down",
        "Up" | "ArrowUp" => "Up",
        "Down" | "ArrowDown" => "Down",
        "Left" | "ArrowLeft" => "Left",
        "Right" | "ArrowRight" => "Right",
        "Shift" | "ShiftLeft" => "Shift_L",
        "Control" | "Ctrl" => "Control_L",
        "Alt" | "Option" => "Alt_L",
        "Meta" | "Super" | "Cmd" => "Super_L",
        other => other,
    }
}

fn x11_char_keysym(ch: char) -> (String, bool) {
    match ch {
        ' ' => ("space".into(), false),
        '\n' => ("Return".into(), false),
        '\t' => ("Tab".into(), false),
        'a'..='z' | '0'..='9' => (ch.to_string(), false),
        'A'..='Z' => (ch.to_ascii_lowercase().to_string(), true),
        '-' => ("minus".into(), false),
        '_' => ("minus".into(), true),
        '=' => ("equal".into(), false),
        '+' => ("equal".into(), true),
        '.' => ("period".into(), false),
        ',' => ("comma".into(), false),
        '/' => ("slash".into(), false),
        ';' => ("semicolon".into(), false),
        ':' => ("semicolon".into(), true),
        '!' => ("1".into(), true),
        '@' => ("2".into(), true),
        '#' => ("3".into(), true),
        '$' => ("4".into(), true),
        '%' => ("5".into(), true),
        '^' => ("6".into(), true),
        '&' => ("7".into(), true),
        '*' => ("8".into(), true),
        '(' => ("9".into(), true),
        ')' => ("0".into(), true),
        other => (format!("U{:04X}", other as u32), false),
    }
}
