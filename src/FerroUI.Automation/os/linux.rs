//! Linux OS-level interaction via runtime `dlopen` of `libX11.so.6` and `libXtst.so.6`
//! (zero build-time system library link requirements; works inside Xvfb and desktop X11).

use crate::annotation::ImageBuffer;
use crate::error::{AutomationError, Result};
use crate::os::{OsInteraction, OsWindowRect};
use crate::protocol::{Modifiers, MouseButton, PointF};
use std::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_void, CString};
use std::thread;
use std::time::Duration;

type DisplayPtr = *mut c_void;
type Window = c_ulong;
type Atom = c_ulong;

const REVERT_TO_PARENT: c_int = 2;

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

struct X11Libs {
    x11: *mut c_void,
    xtst: *mut c_void,
    open_display: unsafe extern "C" fn(*const c_char) -> DisplayPtr,
    close_display: unsafe extern "C" fn(DisplayPtr) -> c_int,
    flush: unsafe extern "C" fn(DisplayPtr) -> c_int,
    free: unsafe extern "C" fn(*mut c_void) -> c_int,
    default_root_window: unsafe extern "C" fn(DisplayPtr) -> Window,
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
            default_root_window: sym!(x11, "XDefaultRootWindow", unsafe extern "C" fn(DisplayPtr) -> Window),
            get_window_attributes: sym!(x11, "XGetWindowAttributes", unsafe extern "C" fn(DisplayPtr, Window, *mut XWindowAttributes) -> c_int),
            get_image: sym!(x11, "XGetImage", unsafe extern "C" fn(DisplayPtr, Window, c_int, c_int, c_uint, c_uint, c_ulong, c_int) -> *mut XImage),
            destroy_image,
            query_tree: sym!(x11, "XQueryTree", unsafe extern "C" fn(DisplayPtr, Window, *mut Window, *mut Window, *mut *mut Window, *mut c_uint) -> c_int),
            intern_atom: sym!(x11, "XInternAtom", unsafe extern "C" fn(DisplayPtr, *const c_char, c_int) -> Atom),
            get_window_property: sym!(x11, "XGetWindowProperty", unsafe extern "C" fn(DisplayPtr, Window, Atom, c_long, c_long, c_int, Atom, *mut Atom, *mut c_int, *mut c_ulong, *mut c_ulong, *mut *mut u8) -> c_int),
            translate_coordinates: sym!(x11, "XTranslateCoordinates", unsafe extern "C" fn(DisplayPtr, Window, Window, c_int, c_int, *mut c_int, *mut c_int, *mut Window) -> c_int),
            raise_window: sym!(x11, "XRaiseWindow", unsafe extern "C" fn(DisplayPtr, Window) -> c_int),
            set_input_focus: sym!(x11, "XSetInputFocus", unsafe extern "C" fn(DisplayPtr, Window, c_int, c_ulong) -> c_int),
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
            return Err(AutomationError::unsupported(
                "XOpenDisplay failed (set DISPLAY or run under xvfb-run)",
            ));
        }
        let res = f(dpy);
        (self.flush)(dpy);
        (self.close_display)(dpy);
        res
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

    unsafe fn window_pid(&self, dpy: DisplayPtr, win: Window, pid_atom: Atom) -> Option<u32> {
        let mut actual_type: Atom = 0;
        let mut actual_format: c_int = 0;
        let mut nitems: c_ulong = 0;
        let mut bytes_after: c_ulong = 0;
        let mut prop: *mut u8 = std::ptr::null_mut();
        let status = (self.get_window_property)(
            dpy,
            win,
            pid_atom,
            0,
            1,
            0,
            0, // AnyPropertyType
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

    unsafe fn find_window_for_pid(&self, dpy: DisplayPtr, target_pid: u32) -> Option<Window> {
        let root = (self.default_root_window)(dpy);
        let pid_name = CString::new("_NET_WM_PID").unwrap();
        let pid_atom = (self.intern_atom)(dpy, pid_name.as_ptr(), 1);
        let mut stack = vec![root];
        let mut fallback: Option<Window> = None;
        while let Some(win) = stack.pop() {
            if win != root {
                let mut attrs: XWindowAttributes = std::mem::zeroed();
                if (self.get_window_attributes)(dpy, win, &mut attrs) != 0
                    && attrs.width > 32
                    && attrs.height > 32
                {
                    if pid_atom != 0 && self.window_pid(dpy, win, pid_atom) == Some(target_pid) {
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

    fn check_ready(&self) -> Result<()> {
        unsafe {
            let libs = X11Libs::load()?;
            libs.with_display(|_| Ok(()))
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
                let mut attrs: XWindowAttributes = std::mem::zeroed();
                if (libs.get_window_attributes)(dpy, root, &mut attrs) == 0
                    || attrs.width <= 0
                    || attrs.height <= 0
                {
                    return Err(AutomationError::transport("XGetWindowAttributes failed"));
                }
                // ZPixmap = 2, AllPlanes = !0
                let img = (libs.get_image)(
                    dpy,
                    root,
                    0,
                    0,
                    attrs.width as c_uint,
                    attrs.height as c_uint,
                    c_long::MAX as c_ulong * 2 + 1,
                    2,
                );
                if img.is_null() {
                    return Err(AutomationError::transport("XGetImage failed"));
                }
                let w = (*img).width as u32;
                let h = (*img).height as u32;
                let bpp = ((*img).bits_per_pixel / 8).max(3) as usize;
                let stride = (*img).bytes_per_line as usize;
                let data =
                    std::slice::from_raw_parts((*img).data as *const u8, stride * (h as usize));
                let mut pixels = vec![0u8; (w as usize) * (h as usize) * 4];
                for y in 0..h as usize {
                    for x in 0..w as usize {
                        let s = y * stride + x * bpp;
                        let d = (y * (w as usize) + x) * 4;
                        pixels[d] = data[s + 2];
                        pixels[d + 1] = data[s + 1];
                        pixels[d + 2] = data[s];
                        pixels[d + 3] = 255;
                    }
                }
                if let Some(destroy) = libs.destroy_image {
                    destroy(img);
                }
                Ok(ImageBuffer {
                    width: w,
                    height: h,
                    pixels,
                })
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
