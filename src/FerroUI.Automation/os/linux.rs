//! Linux OS-level interaction via runtime `dlopen` of `libX11.so.6` and `libXtst.so.6`
//! (zero build-time system library link requirements; works inside Xvfb and desktop X11).

use crate::annotation::ImageBuffer;
use crate::error::{AutomationError, Result};
use crate::os::OsInteraction;
use crate::protocol::{MouseButton, PointF};
use std::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_void, CString};

type DisplayPtr = *mut c_void;
type Window = c_ulong;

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
    // Remaining function pointers omitted; accessed via XGetPixel / XDestroyImage.
}

struct X11Libs {
    x11: *mut c_void,
    xtst: *mut c_void,
    open_display: unsafe extern "C" fn(*const c_char) -> DisplayPtr,
    close_display: unsafe extern "C" fn(DisplayPtr) -> c_int,
    flush: unsafe extern "C" fn(DisplayPtr) -> c_int,
    default_root_window: unsafe extern "C" fn(DisplayPtr) -> Window,
    get_window_attributes: unsafe extern "C" fn(DisplayPtr, Window, *mut XWindowAttributes) -> c_int,
    get_image: unsafe extern "C" fn(DisplayPtr, Window, c_int, c_int, c_uint, c_uint, c_ulong, c_int) -> *mut XImage,
    destroy_image: Option<unsafe extern "C" fn(*mut XImage) -> c_int>,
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
                    return Err(AutomationError::unsupported(format!("missing X11 symbol {}", $name)));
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
            Some(std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut XImage) -> c_int>(destroy_ptr))
        };
        Ok(Self {
            x11,
            xtst,
            open_display: sym!(x11, "XOpenDisplay", unsafe extern "C" fn(*const c_char) -> DisplayPtr),
            close_display: sym!(x11, "XCloseDisplay", unsafe extern "C" fn(DisplayPtr) -> c_int),
            flush: sym!(x11, "XFlush", unsafe extern "C" fn(DisplayPtr) -> c_int),
            default_root_window: sym!(x11, "XDefaultRootWindow", unsafe extern "C" fn(DisplayPtr) -> Window),
            get_window_attributes: sym!(x11, "XGetWindowAttributes", unsafe extern "C" fn(DisplayPtr, Window, *mut XWindowAttributes) -> c_int),
            get_image: sym!(x11, "XGetImage", unsafe extern "C" fn(DisplayPtr, Window, c_int, c_int, c_uint, c_uint, c_ulong, c_int) -> *mut XImage),
            destroy_image,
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
        let btn: c_uint = match button {
            MouseButton::Left => 1,
            MouseButton::Middle => 2,
            MouseButton::Right => 3,
            MouseButton::XButton1 => 8,
            MouseButton::XButton2 => 9,
        };
        unsafe {
            let libs = X11Libs::load()?;
            libs.with_display(|dpy| {
                (libs.fake_motion)(dpy, -1, point.x.round() as c_int, point.y.round() as c_int, 0);
                (libs.fake_button)(dpy, btn, 1, 0);
                (libs.fake_button)(dpy, btn, 0, 0);
                Ok(())
            })
        }
    }

    fn type_text(&self, text: &str) -> Result<()> {
        unsafe {
            let libs = X11Libs::load()?;
            libs.with_display(|dpy| {
                for ch in text.chars() {
                    let sym_name = match ch {
                        ' ' => "space".to_owned(),
                        '\n' => "Return".to_owned(),
                        '\t' => "Tab".to_owned(),
                        other if other.is_ascii_alphanumeric() => other.to_string(),
                        other => format!("U{:04X}", other as u32),
                    };
                    let c = CString::new(sym_name).unwrap();
                    let sym = (libs.string_to_keysym)(c.as_ptr());
                    let code = (libs.keysym_to_keycode)(dpy, sym);
                    if code != 0 {
                        (libs.fake_key)(dpy, c_uint::from(code), 1, 0);
                        (libs.fake_key)(dpy, c_uint::from(code), 0, 0);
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
                let data = std::slice::from_raw_parts((*img).data as *const u8, stride * (h as usize));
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
}
