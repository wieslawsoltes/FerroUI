//! macOS OS-level interaction via pure native CoreGraphics (`CGEventPost`, `CGWindowListCopyWindowInfo`),
//! ApplicationServices (`AXIsProcessTrusted`, `AXUIElement`), CoreFoundation, and `screencapture`.
//!
//! Zero AppleScript / `osascript` shell-outs — all window discovery, focus activation, and HID input
//! injection use Apple's native C APIs directly.

use crate::annotation::ImageBuffer;
use crate::error::{AutomationError, Result};
use crate::os::{OsCapabilities, OsInteraction, OsScreenInfo, OsWindowInfo, OsWindowRect};
use crate::protocol::{Modifiers, MouseButton, PointF};
use std::ffi::{c_char, c_void, CStr};
use std::io::Write;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CGPoint {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CGSize {
    width: f64,
    height: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CGRect {
    origin: CGPoint,
    size: CGSize,
}

type CGEventRef = *mut c_void;
type CGEventSourceRef = *mut c_void;
type CFTypeRef = *const c_void;
type CFArrayRef = *const c_void;
type CFDictionaryRef = *const c_void;
type CFStringRef = *const c_void;
type CFNumberRef = *const c_void;
type AXUIElementRef = *mut c_void;

const K_CG_HID_EVENT_TAP: u32 = 0;
const K_CG_EVENT_LEFT_MOUSE_DOWN: u32 = 1;
const K_CG_EVENT_LEFT_MOUSE_UP: u32 = 2;
const K_CG_EVENT_RIGHT_MOUSE_DOWN: u32 = 3;
const K_CG_EVENT_RIGHT_MOUSE_UP: u32 = 4;
const K_CG_EVENT_MOUSE_MOVED: u32 = 5;
const K_CG_EVENT_LEFT_MOUSE_DRAGGED: u32 = 6;
const K_CG_EVENT_RIGHT_MOUSE_DRAGGED: u32 = 7;
const K_CG_EVENT_OTHER_MOUSE_DOWN: u32 = 25;
const K_CG_EVENT_OTHER_MOUSE_UP: u32 = 26;
const K_CG_EVENT_OTHER_MOUSE_DRAGGED: u32 = 27;
const K_CG_MOUSE_BUTTON_LEFT: u32 = 0;
const K_CG_MOUSE_BUTTON_RIGHT: u32 = 1;
const K_CG_MOUSE_BUTTON_CENTER: u32 = 2;
const K_CG_MOUSE_EVENT_CLICK_STATE: u32 = 1;
const K_CG_SCROLL_EVENT_UNIT_PIXEL: u32 = 0;

const K_CG_EVENT_FLAG_MASK_SHIFT: u64 = 1 << 17;
const K_CG_EVENT_FLAG_MASK_CONTROL: u64 = 1 << 18;
const K_CG_EVENT_FLAG_MASK_ALTERNATE: u64 = 1 << 19;
const K_CG_EVENT_FLAG_MASK_COMMAND: u64 = 1 << 20;

const K_CG_WINDOW_LIST_OPTION_ON_SCREEN_ONLY: u32 = 1 << 0;
const K_CG_WINDOW_LIST_EXCLUDE_DESKTOP_ELEMENTS: u32 = 1 << 4;
const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
const K_CF_NUMBER_SINT64_TYPE: isize = 4;
const K_AX_VALUE_CGPOINT_TYPE: u32 = 1;
const K_AX_VALUE_CGSIZE_TYPE: u32 = 2;

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXUIElementCreateApplication(pid: i32) -> AXUIElementRef;
    fn AXUIElementSetAttributeValue(
        element: AXUIElementRef,
        attribute: CFStringRef,
        value: CFTypeRef,
    ) -> i32;
    fn AXUIElementCopyAttributeValue(
        element: AXUIElementRef,
        attribute: CFStringRef,
        value: *mut CFTypeRef,
    ) -> i32;
    fn AXUIElementPerformAction(element: AXUIElementRef, action: CFStringRef) -> i32;
    fn AXValueCreate(value_type: u32, value_ptr: *const c_void) -> CFTypeRef;
    fn AXValueGetValue(value: CFTypeRef, value_type: u32, value_ptr: *mut c_void) -> u8;
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGMainDisplayID() -> u32;
    fn CGDisplayPixelsWide(display: u32) -> usize;
    fn CGDisplayPixelsHigh(display: u32) -> usize;
    fn CGDisplayCopyDisplayMode(display: u32) -> *const c_void;
    fn CGDisplayModeGetPixelWidth(mode: *const c_void) -> usize;
    fn CGDisplayModeRelease(mode: *const c_void);
    fn CGEventCreateMouseEvent(
        source: CGEventSourceRef,
        mouse_type: u32,
        mouse_cursor_position: CGPoint,
        mouse_button: u32,
    ) -> CGEventRef;
    fn CGEventCreateScrollWheelEvent(
        source: CGEventSourceRef,
        units: u32,
        wheel_count: u32,
        wheel1: i32,
        ...
    ) -> CGEventRef;
    fn CGEventCreateKeyboardEvent(
        source: CGEventSourceRef,
        virtual_key: u16,
        key_down: u8,
    ) -> CGEventRef;
    fn CGEventSetIntegerValueField(event: CGEventRef, field: u32, value: i64);
    fn CGEventSetFlags(event: CGEventRef, flags: u64);
    fn CGEventKeyboardSetUnicodeString(
        event: CGEventRef,
        string_length: usize,
        unicode_string: *const u16,
    );
    fn CGEventPost(tap: u32, event: CGEventRef);
    fn CGWindowListCopyWindowInfo(option: u32, relative_to_window: u32) -> CFArrayRef;
    fn CGRectMakeWithDictionaryRepresentation(dict: CFDictionaryRef, rect: *mut CGRect) -> u8;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    static kCFBooleanTrue: CFTypeRef;
    static kCFBooleanFalse: CFTypeRef;
    fn CFRelease(cf: CFTypeRef);
    fn CFArrayGetCount(the_array: CFArrayRef) -> isize;
    fn CFArrayGetValueAtIndex(the_array: CFArrayRef, idx: isize) -> CFTypeRef;
    fn CFDictionaryGetValue(the_dict: CFDictionaryRef, key: CFTypeRef) -> CFTypeRef;
    fn CFNumberGetValue(number: CFNumberRef, the_type: isize, value_ptr: *mut c_void) -> u8;
    fn CFStringCreateWithBytes(
        alloc: CFTypeRef,
        bytes: *const u8,
        num_bytes: isize,
        encoding: u32,
        is_external_representation: u8,
    ) -> CFStringRef;
    fn CFStringGetCString(
        the_string: CFStringRef,
        buffer: *mut c_char,
        buffer_size: isize,
        encoding: u32,
    ) -> u8;
}

struct CfOwned(CFTypeRef);

impl Drop for CfOwned {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CFRelease(self.0) };
        }
    }
}

fn cf_str(s: &str) -> CfOwned {
    let ptr = unsafe {
        CFStringCreateWithBytes(
            std::ptr::null(),
            s.as_ptr(),
            s.len() as isize,
            K_CF_STRING_ENCODING_UTF8,
            0,
        )
    };
    CfOwned(ptr)
}

unsafe fn cf_string_to_rust(s: CFStringRef) -> Option<String> {
    if s.is_null() {
        return None;
    }
    let mut buf = [0u8; 512];
    if CFStringGetCString(
        s,
        buf.as_mut_ptr().cast::<c_char>(),
        buf.len() as isize,
        K_CF_STRING_ENCODING_UTF8,
    ) != 0
    {
        CStr::from_ptr(buf.as_ptr().cast::<c_char>())
            .to_str()
            .ok()
            .map(ToOwned::to_owned)
    } else {
        None
    }
}

unsafe fn dict_i64(dict: CFDictionaryRef, key: &str) -> Option<i64> {
    let k = cf_str(key);
    let val = CFDictionaryGetValue(dict, k.0);
    if val.is_null() {
        return None;
    }
    let mut out: i64 = 0;
    if CFNumberGetValue(val, K_CF_NUMBER_SINT64_TYPE, (&mut out as *mut i64).cast()) != 0 {
        Some(out)
    } else {
        None
    }
}

unsafe fn dict_string(dict: CFDictionaryRef, key: &str) -> Option<String> {
    let k = cf_str(key);
    let val = CFDictionaryGetValue(dict, k.0);
    cf_string_to_rust(val)
}

unsafe fn dict_bounds(dict: CFDictionaryRef) -> Option<CGRect> {
    let k = cf_str("kCGWindowBounds");
    let b = CFDictionaryGetValue(dict, k.0);
    if b.is_null() {
        return None;
    }
    let mut rect = CGRect::default();
    if CGRectMakeWithDictionaryRepresentation(b, &mut rect) != 0 {
        Some(rect)
    } else {
        None
    }
}

/// macOS native OS backend.
pub struct MacOsBackend;

impl MacOsBackend {
    fn button_events(button: MouseButton) -> (u32, u32, u32, u32) {
        match button {
            MouseButton::Right => (
                K_CG_EVENT_RIGHT_MOUSE_DOWN,
                K_CG_EVENT_RIGHT_MOUSE_DRAGGED,
                K_CG_EVENT_RIGHT_MOUSE_UP,
                K_CG_MOUSE_BUTTON_RIGHT,
            ),
            MouseButton::Middle => (
                K_CG_EVENT_OTHER_MOUSE_DOWN,
                K_CG_EVENT_OTHER_MOUSE_DRAGGED,
                K_CG_EVENT_OTHER_MOUSE_UP,
                K_CG_MOUSE_BUTTON_CENTER,
            ),
            _ => (
                K_CG_EVENT_LEFT_MOUSE_DOWN,
                K_CG_EVENT_LEFT_MOUSE_DRAGGED,
                K_CG_EVENT_LEFT_MOUSE_UP,
                K_CG_MOUSE_BUTTON_LEFT,
            ),
        }
    }

    fn post_mouse(ty: u32, point: PointF, btn: u32, click_state: Option<i64>) -> Result<()> {
        let pt = CGPoint {
            x: point.x,
            y: point.y,
        };
        unsafe {
            let ev = CGEventCreateMouseEvent(std::ptr::null_mut(), ty, pt, btn);
            if ev.is_null() {
                return Err(AutomationError::transport("CGEventCreateMouseEvent failed"));
            }
            if let Some(state) = click_state {
                CGEventSetIntegerValueField(ev, K_CG_MOUSE_EVENT_CLICK_STATE, state);
            }
            CGEventPost(K_CG_HID_EVENT_TAP, ev);
            CFRelease(ev);
        }
        Ok(())
    }
}

impl OsInteraction for MacOsBackend {
    fn backend_name(&self) -> &'static str {
        "macos-cgevent"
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
        let trusted = unsafe { AXIsProcessTrusted() } != 0;
        if !trusted {
            return Err(AutomationError::unsupported(
                "macOS Accessibility permission not granted (System Settings -> Privacy & Security -> Accessibility)",
            ));
        }
        Ok(())
    }

    fn screen_info(&self) -> Result<OsScreenInfo> {
        unsafe {
            let display = CGMainDisplayID();
            let logical_w = CGDisplayPixelsWide(display) as u32;
            let logical_h = CGDisplayPixelsHigh(display) as u32;
            let mut scale = 1.0_f64;
            let mode = CGDisplayCopyDisplayMode(display);
            if !mode.is_null() {
                let phys_w = CGDisplayModeGetPixelWidth(mode) as f64;
                if logical_w > 0 && phys_w > 0.0 {
                    scale = (phys_w / f64::from(logical_w)).clamp(1.0, 4.0);
                }
                CGDisplayModeRelease(mode);
            }
            Ok(OsScreenInfo {
                width: logical_w,
                height: logical_h,
                scale,
                orientation: if logical_h > logical_w {
                    "portrait".to_owned()
                } else {
                    "landscape".to_owned()
                },
            })
        }
    }

    fn mouse_move(&self, point: PointF) -> Result<()> {
        self.check_ready()?;
        Self::post_mouse(K_CG_EVENT_MOUSE_MOVED, point, K_CG_MOUSE_BUTTON_LEFT, None)
    }

    fn mouse_down(&self, point: PointF, button: MouseButton) -> Result<()> {
        self.check_ready()?;
        let (down_ty, _, _, btn) = Self::button_events(button);
        Self::post_mouse(K_CG_EVENT_MOUSE_MOVED, point, btn, None)?;
        thread::sleep(Duration::from_millis(6));
        Self::post_mouse(down_ty, point, btn, Some(1))
    }

    fn mouse_up(&self, point: PointF, button: MouseButton) -> Result<()> {
        self.check_ready()?;
        let (_, _, up_ty, btn) = Self::button_events(button);
        Self::post_mouse(up_ty, point, btn, Some(1))
    }

    fn mouse_click(&self, point: PointF, button: MouseButton) -> Result<()> {
        self.check_ready()?;
        let (down_ty, _, up_ty, btn) = Self::button_events(button);
        Self::post_mouse(K_CG_EVENT_MOUSE_MOVED, point, btn, None)?;
        thread::sleep(Duration::from_millis(8));
        Self::post_mouse(down_ty, point, btn, Some(1))?;
        thread::sleep(Duration::from_millis(12));
        Self::post_mouse(up_ty, point, btn, Some(1))?;
        Ok(())
    }

    fn mouse_double_click(&self, point: PointF, button: MouseButton) -> Result<()> {
        self.check_ready()?;
        let (down_ty, _, up_ty, btn) = Self::button_events(button);
        Self::post_mouse(K_CG_EVENT_MOUSE_MOVED, point, btn, None)?;
        thread::sleep(Duration::from_millis(8));
        for click in [1i64, 2i64] {
            Self::post_mouse(down_ty, point, btn, Some(click))?;
            thread::sleep(Duration::from_millis(10));
            Self::post_mouse(up_ty, point, btn, Some(click))?;
            thread::sleep(Duration::from_millis(20));
        }
        Ok(())
    }

    fn mouse_drag(
        &self,
        from: PointF,
        to: PointF,
        button: MouseButton,
        steps: u32,
    ) -> Result<()> {
        self.check_ready()?;
        let (down_ty, drag_ty, up_ty, btn) = Self::button_events(button);
        let steps = steps.max(2);
        Self::post_mouse(K_CG_EVENT_MOUSE_MOVED, from, btn, None)?;
        thread::sleep(Duration::from_millis(10));
        Self::post_mouse(down_ty, from, btn, Some(1))?;
        thread::sleep(Duration::from_millis(12));
        for s in 1..=steps {
            let t = f64::from(s) / f64::from(steps);
            let pt = PointF::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
            Self::post_mouse(drag_ty, pt, btn, None)?;
            thread::sleep(Duration::from_millis(10));
        }
        Self::post_mouse(up_ty, to, btn, Some(1))?;
        Ok(())
    }

    fn mouse_wheel(&self, point: PointF, delta_x: f64, delta_y: f64) -> Result<()> {
        self.check_ready()?;
        Self::post_mouse(K_CG_EVENT_MOUSE_MOVED, point, K_CG_MOUSE_BUTTON_LEFT, None)?;
        thread::sleep(Duration::from_millis(8));
        let dy = (delta_y * 32.0).round() as i32;
        let dx = (delta_x * 32.0).round() as i32;
        unsafe {
            let ev = CGEventCreateScrollWheelEvent(
                std::ptr::null_mut(),
                K_CG_SCROLL_EVENT_UNIT_PIXEL,
                2,
                dy,
                dx,
            );
            if ev.is_null() {
                return Err(AutomationError::transport(
                    "CGEventCreateScrollWheelEvent failed",
                ));
            }
            CGEventPost(K_CG_HID_EVENT_TAP, ev);
            CFRelease(ev);
        }
        Ok(())
    }

    fn key_down(&self, key: &str) -> Result<()> {
        self.check_ready()?;
        let vk = macos_virtual_keycode(key).ok_or_else(|| {
            AutomationError::invalid_input(format!("unsupported macOS virtual key '{key}'"))
        })?;
        unsafe {
            let ev = CGEventCreateKeyboardEvent(std::ptr::null_mut(), vk, 1);
            if ev.is_null() {
                return Err(AutomationError::transport("CGEventCreateKeyboardEvent failed"));
            }
            CGEventPost(K_CG_HID_EVENT_TAP, ev);
            CFRelease(ev);
        }
        Ok(())
    }

    fn key_up(&self, key: &str) -> Result<()> {
        self.check_ready()?;
        let vk = macos_virtual_keycode(key).ok_or_else(|| {
            AutomationError::invalid_input(format!("unsupported macOS virtual key '{key}'"))
        })?;
        unsafe {
            let ev = CGEventCreateKeyboardEvent(std::ptr::null_mut(), vk, 0);
            if ev.is_null() {
                return Err(AutomationError::transport("CGEventCreateKeyboardEvent failed"));
            }
            CGEventPost(K_CG_HID_EVENT_TAP, ev);
            CFRelease(ev);
        }
        Ok(())
    }

    fn key_press(&self, key: &str, modifiers: Modifiers) -> Result<()> {
        self.check_ready()?;
        let vk = macos_virtual_keycode(key).ok_or_else(|| {
            AutomationError::invalid_input(format!("unsupported macOS virtual key '{key}'"))
        })?;
        let mut flags = 0u64;
        if modifiers.shift {
            flags |= K_CG_EVENT_FLAG_MASK_SHIFT;
        }
        if modifiers.ctrl {
            flags |= K_CG_EVENT_FLAG_MASK_CONTROL;
        }
        if modifiers.alt {
            flags |= K_CG_EVENT_FLAG_MASK_ALTERNATE;
        }
        if modifiers.meta {
            flags |= K_CG_EVENT_FLAG_MASK_COMMAND;
        }
        unsafe {
            for down in [1u8, 0u8] {
                let ev = CGEventCreateKeyboardEvent(std::ptr::null_mut(), vk, down);
                if ev.is_null() {
                    return Err(AutomationError::transport(
                        "CGEventCreateKeyboardEvent failed",
                    ));
                }
                if flags != 0 {
                    CGEventSetFlags(ev, flags);
                }
                CGEventPost(K_CG_HID_EVENT_TAP, ev);
                CFRelease(ev);
                thread::sleep(Duration::from_millis(8));
            }
        }
        Ok(())
    }

    fn type_text(&self, text: &str) -> Result<()> {
        self.check_ready()?;
        for ch in text.chars() {
            let mut buf = [0u16; 2];
            let units = ch.encode_utf16(&mut buf);
            unsafe {
                for down in [1u8, 0u8] {
                    let ev = CGEventCreateKeyboardEvent(std::ptr::null_mut(), 0, down);
                    if ev.is_null() {
                        return Err(AutomationError::transport(
                            "CGEventCreateKeyboardEvent failed",
                        ));
                    }
                    CGEventKeyboardSetUnicodeString(ev, units.len(), units.as_ptr());
                    CGEventPost(K_CG_HID_EVENT_TAP, ev);
                    CFRelease(ev);
                }
            }
            thread::sleep(Duration::from_millis(6));
        }
        Ok(())
    }

    fn capture_screen(&self) -> Result<ImageBuffer> {
        let tmp = std::env::temp_dir().join(format!(
            "ferroui-macos-screen-{}-{}.png",
            std::process::id(),
            Instant::now().elapsed().as_nanos()
        ));
        let status = Command::new("screencapture")
            .args(["-x", "-t", "png"])
            .arg(&tmp)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| AutomationError::transport(format!("screencapture failed: {e}")))?;
        if !status.success() {
            let _ = std::fs::remove_file(&tmp);
            return Err(AutomationError::unsupported(
                "screencapture failed (check macOS Screen Recording permission)",
            ));
        }
        let bytes = std::fs::read(&tmp)?;
        let _ = std::fs::remove_file(&tmp);
        ImageBuffer::from_png(&bytes)
    }

    fn capture_window_for_pid(&self, pid: u32) -> Result<ImageBuffer> {
        let win_id = self
            .list_windows_for_pid(pid)?
            .into_iter()
            .find(|w| w.id > 0)
            .map(|w| w.id);
        let Some(wid) = win_id else {
            return self.capture_screen();
        };
        let tmp = std::env::temp_dir().join(format!(
            "ferroui-macos-win-{}-{}.png",
            pid,
            Instant::now().elapsed().as_nanos()
        ));
        let wid_s = wid.to_string();
        let status = Command::new("screencapture")
            .args(["-x", "-o", "-l", &wid_s, "-t", "png"])
            .arg(&tmp)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if let Ok(st) = status {
            if st.success() {
                if let Ok(bytes) = std::fs::read(&tmp) {
                    let _ = std::fs::remove_file(&tmp);
                    if let Ok(img) = ImageBuffer::from_png(&bytes) {
                        return Ok(img);
                    }
                }
            }
        }
        let _ = std::fs::remove_file(&tmp);
        self.capture_screen()
    }

    fn list_windows(&self) -> Result<Vec<OsWindowInfo>> {
        let mut out = Vec::new();
        unsafe {
            let list = CGWindowListCopyWindowInfo(
                K_CG_WINDOW_LIST_OPTION_ON_SCREEN_ONLY | K_CG_WINDOW_LIST_EXCLUDE_DESKTOP_ELEMENTS,
                0,
            );
            if list.is_null() {
                return Ok(out);
            }
            let _owned = CfOwned(list);
            let count = CFArrayGetCount(list);
            for i in 0..count {
                let dict = CFArrayGetValueAtIndex(list, i);
                if dict.is_null() {
                    continue;
                }
                if dict_i64(dict, "kCGWindowLayer").unwrap_or(0) != 0 {
                    continue;
                }
                let Some(rect) = dict_bounds(dict) else {
                    continue;
                };
                if rect.size.width < 32.0 || rect.size.height < 32.0 {
                    continue;
                }
                let id = dict_i64(dict, "kCGWindowNumber").unwrap_or(0).max(0) as u64;
                let pid = dict_i64(dict, "kCGWindowOwnerPID").unwrap_or(0).max(0) as u32;
                let title = dict_string(dict, "kCGWindowName")
                    .or_else(|| dict_string(dict, "kCGWindowOwnerName"))
                    .unwrap_or_default();
                out.push(OsWindowInfo {
                    id,
                    pid,
                    title,
                    bounds: OsWindowRect {
                        x: rect.origin.x,
                        y: rect.origin.y,
                        width: rect.size.width,
                        height: rect.size.height,
                        input_scale: 1.0,
                    },
                    focused: i == 0,
                    minimized: false,
                });
            }
        }
        Ok(out)
    }

    fn window_rect_for_pid(&self, pid: u32) -> Result<OsWindowRect> {
        unsafe {
            let list = CGWindowListCopyWindowInfo(
                K_CG_WINDOW_LIST_OPTION_ON_SCREEN_ONLY | K_CG_WINDOW_LIST_EXCLUDE_DESKTOP_ELEMENTS,
                0,
            );
            if list.is_null() {
                return Err(AutomationError::transport(
                    "CGWindowListCopyWindowInfo returned null",
                ));
            }
            let _owned = CfOwned(list);
            let count = CFArrayGetCount(list);
            for i in 0..count {
                let dict = CFArrayGetValueAtIndex(list, i);
                if dict.is_null() {
                    continue;
                }
                if dict_i64(dict, "kCGWindowOwnerPID") != Some(i64::from(pid)) {
                    continue;
                }
                if dict_i64(dict, "kCGWindowLayer").unwrap_or(0) != 0 {
                    continue;
                }
                if let Some(rect) = dict_bounds(dict) {
                    if rect.size.width > 32.0 && rect.size.height > 32.0 {
                        return Ok(OsWindowRect {
                            x: rect.origin.x,
                            y: rect.origin.y,
                            width: rect.size.width,
                            height: rect.size.height,
                            input_scale: 1.0,
                        });
                    }
                }
            }
        }
        Err(AutomationError::unsupported(format!(
            "no on-screen CoreGraphics window found for pid {pid}"
        )))
    }

    fn focus_window_for_pid(&self, pid: u32) -> Result<()> {
        self.check_ready()?;
        unsafe {
            let app = AXUIElementCreateApplication(pid as i32);
            if app.is_null() {
                return Err(AutomationError::transport(
                    "AXUIElementCreateApplication failed",
                ));
            }
            let _owned = CfOwned(app.cast());
            let attr = cf_str("AXFrontmost");
            let _ = AXUIElementSetAttributeValue(app, attr.0, kCFBooleanTrue);
            if let Some(wins) = ax_copy_attr(app, "AXWindows") {
                if CFArrayGetCount(wins.0) > 0 {
                    let win = CFArrayGetValueAtIndex(wins.0, 0) as AXUIElementRef;
                    if !win.is_null() {
                        let raise = cf_str("AXRaise");
                        let _ = AXUIElementPerformAction(win, raise.0);
                    }
                }
            }
        }
        thread::sleep(Duration::from_millis(120));
        Ok(())
    }

    fn move_window_for_pid(&self, pid: u32, x: f64, y: f64) -> Result<()> {
        self.check_ready()?;
        with_first_ax_window(pid, |win| unsafe {
            let pt = CGPoint { x, y };
            let val = AXValueCreate(K_AX_VALUE_CGPOINT_TYPE, (&pt as *const CGPoint).cast());
            if val.is_null() {
                return Err(AutomationError::transport("AXValueCreate(CGPoint) failed"));
            }
            let _owned = CfOwned(val);
            let attr = cf_str("AXPosition");
            let rc = AXUIElementSetAttributeValue(win, attr.0, val);
            if rc != 0 {
                return Err(AutomationError::transport(format!(
                    "AXUIElementSetAttributeValue(AXPosition) failed ({rc})"
                )));
            }
            Ok(())
        })
    }

    fn resize_window_for_pid(&self, pid: u32, width: f64, height: f64) -> Result<()> {
        self.check_ready()?;
        with_first_ax_window(pid, |win| unsafe {
            let sz = CGSize { width, height };
            let val = AXValueCreate(K_AX_VALUE_CGSIZE_TYPE, (&sz as *const CGSize).cast());
            if val.is_null() {
                return Err(AutomationError::transport("AXValueCreate(CGSize) failed"));
            }
            let _owned = CfOwned(val);
            let attr = cf_str("AXSize");
            let rc = AXUIElementSetAttributeValue(win, attr.0, val);
            if rc != 0 {
                return Err(AutomationError::transport(format!(
                    "AXUIElementSetAttributeValue(AXSize) failed ({rc})"
                )));
            }
            Ok(())
        })
    }

    fn minimize_window_for_pid(&self, pid: u32) -> Result<()> {
        self.check_ready()?;
        with_first_ax_window(pid, |win| unsafe {
            let attr = cf_str("AXMinimized");
            let _ = AXUIElementSetAttributeValue(win, attr.0, kCFBooleanTrue);
            Ok(())
        })
    }

    fn maximize_window_for_pid(&self, pid: u32) -> Result<()> {
        self.check_ready()?;
        with_first_ax_window(pid, |win| unsafe {
            if let Some(btn) = ax_copy_attr(win, "AXZoomButton") {
                let press = cf_str("AXPress");
                let _ = AXUIElementPerformAction(btn.0 as AXUIElementRef, press.0);
            }
            Ok(())
        })
    }

    fn restore_window_for_pid(&self, pid: u32) -> Result<()> {
        self.check_ready()?;
        with_first_ax_window(pid, |win| unsafe {
            let attr = cf_str("AXMinimized");
            let _ = AXUIElementSetAttributeValue(win, attr.0, kCFBooleanFalse);
            let raise = cf_str("AXRaise");
            let _ = AXUIElementPerformAction(win, raise.0);
            Ok(())
        })
    }

    fn close_window_for_pid(&self, pid: u32) -> Result<()> {
        self.check_ready()?;
        with_first_ax_window(pid, |win| unsafe {
            if let Some(btn) = ax_copy_attr(win, "AXCloseButton") {
                let press = cf_str("AXPress");
                let _ = AXUIElementPerformAction(btn.0 as AXUIElementRef, press.0);
            }
            Ok(())
        })
    }

    fn get_clipboard(&self) -> Result<String> {
        let out = Command::new("pbpaste")
            .output()
            .map_err(|e| AutomationError::transport(format!("pbpaste failed: {e}")))?;
        if !out.status.success() {
            return Err(AutomationError::transport("pbpaste returned non-zero status"));
        }
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    }

    fn set_clipboard(&self, text: &str) -> Result<()> {
        let mut child = Command::new("pbcopy")
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| AutomationError::transport(format!("pbcopy failed: {e}")))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(text.as_bytes())?;
        }
        let st = child.wait()?;
        if !st.success() {
            return Err(AutomationError::transport("pbcopy returned non-zero status"));
        }
        Ok(())
    }

    fn native_accessibility_summary(&self, pid: u32) -> Result<String> {
        self.check_ready()?;
        let mut out = String::new();
        unsafe {
            let app = AXUIElementCreateApplication(pid as i32);
            if app.is_null() {
                return Err(AutomationError::transport(
                    "AXUIElementCreateApplication failed",
                ));
            }
            let _owned = CfOwned(app.cast());
            ax_dump_summary(app, 0, 4, &mut out);
        }
        Ok(out)
    }

    fn click_native_dialog_button(&self, pid: u32, button_label: &str) -> Result<bool> {
        self.check_ready()?;
        unsafe {
            let app = AXUIElementCreateApplication(pid as i32);
            if app.is_null() {
                return Ok(false);
            }
            let _owned_app = CfOwned(app.cast());
            let Some(wins) = ax_copy_attr(app, "AXWindows") else {
                return Ok(false);
            };
            let wcount = CFArrayGetCount(wins.0);
            for wi in 0..wcount {
                let win = CFArrayGetValueAtIndex(wins.0, wi) as AXUIElementRef;
                if win.is_null() {
                    continue;
                }
                if let Some(sheets) = ax_copy_attr(win, "AXSheets") {
                    let scount = CFArrayGetCount(sheets.0);
                    for si in 0..scount {
                        let sheet = CFArrayGetValueAtIndex(sheets.0, si) as AXUIElementRef;
                        if !sheet.is_null() && ax_press_button_recursive(sheet, button_label, 0) {
                            return Ok(true);
                        }
                    }
                }
                if let Some(children) = ax_copy_attr(win, "AXChildren") {
                    let ccount = CFArrayGetCount(children.0);
                    for ci in 0..ccount {
                        let child = CFArrayGetValueAtIndex(children.0, ci) as AXUIElementRef;
                        if child.is_null() {
                            continue;
                        }
                        let role = ax_copy_attr(child, "AXRole")
                            .and_then(|v| cf_string_to_rust(v.0))
                            .unwrap_or_default();
                        if matches!(role.as_str(), "AXSheet" | "AXDialog" | "AXWindow")
                            && ax_press_button_recursive(child, button_label, 0)
                        {
                            return Ok(true);
                        }
                    }
                }
                // Also inspect standalone alert dialog windows (role AXDialog / AXSheet).
                let subrole = ax_copy_attr(win, "AXSubrole")
                    .and_then(|v| cf_string_to_rust(v.0))
                    .unwrap_or_default();
                if matches!(subrole.as_str(), "AXDialog" | "AXSystemDialog" | "AXSheet")
                    && ax_press_button_recursive(win, button_label, 0)
                {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
}

unsafe fn ax_press_button_recursive(el: AXUIElementRef, label: &str, depth: usize) -> bool {
    if depth > 6 {
        return false;
    }
    let role = ax_copy_attr(el, "AXRole")
        .and_then(|v| cf_string_to_rust(v.0))
        .unwrap_or_default();
    if role == "AXButton" {
        let title = ax_copy_attr(el, "AXTitle")
            .and_then(|v| cf_string_to_rust(v.0))
            .unwrap_or_default();
        if title.eq_ignore_ascii_case(label) {
            let press = cf_str("AXPress");
            return AXUIElementPerformAction(el, press.0) == 0;
        }
    }
    if let Some(children) = ax_copy_attr(el, "AXChildren") {
        let count = CFArrayGetCount(children.0);
        for i in 0..count {
            let child = CFArrayGetValueAtIndex(children.0, i) as AXUIElementRef;
            if !child.is_null() && ax_press_button_recursive(child, label, depth + 1) {
                return true;
            }
        }
    }
    false
}

fn with_first_ax_window<T>(pid: u32, f: impl FnOnce(AXUIElementRef) -> Result<T>) -> Result<T> {
    unsafe {
        let app = AXUIElementCreateApplication(pid as i32);
        if app.is_null() {
            return Err(AutomationError::transport("AXUIElementCreateApplication failed"));
        }
        let _owned_app = CfOwned(app.cast());
        let wins = ax_copy_attr(app, "AXWindows").ok_or_else(|| {
            AutomationError::not_found(format!("no AXWindows found for pid {pid}"))
        })?;
        if CFArrayGetCount(wins.0) <= 0 {
            return Err(AutomationError::not_found(format!(
                "empty AXWindows list for pid {pid}"
            )));
        }
        let win = CFArrayGetValueAtIndex(wins.0, 0) as AXUIElementRef;
        if win.is_null() {
            return Err(AutomationError::not_found(format!(
                "null AXWindow for pid {pid}"
            )));
        }
        f(win)
    }
}

unsafe fn ax_dump_summary(el: AXUIElementRef, depth: usize, max_depth: usize, out: &mut String) {
    if depth > max_depth || out.len() > 16_384 {
        return;
    }
    let role = ax_copy_attr(el, "AXRole")
        .and_then(|v| cf_string_to_rust(v.0))
        .unwrap_or_else(|| "AXElement".to_owned());
    let title = ax_copy_attr(el, "AXTitle")
        .or_else(|| ax_copy_attr(el, "AXDescription"))
        .and_then(|v| cf_string_to_rust(v.0))
        .unwrap_or_default();
    for _ in 0..depth {
        out.push_str("  ");
    }
    out.push_str(&role);
    if !title.is_empty() {
        out.push_str(" \"");
        out.push_str(&title);
        out.push('"');
    }
    out.push('\n');
    if let Some(children) = ax_copy_attr(el, "AXChildren") {
        let count = CFArrayGetCount(children.0).min(32);
        for i in 0..count {
            let child = CFArrayGetValueAtIndex(children.0, i) as AXUIElementRef;
            if !child.is_null() {
                ax_dump_summary(child, depth + 1, max_depth, out);
            }
        }
    }
}

/// Performs an Option-held drag on macOS (used by `Simulator.app` for native 2-finger pinch).
pub(crate) fn option_drag(from: PointF, to: PointF, steps: u32) -> Result<()> {
    MacOsBackend.check_ready()?;
    let steps = steps.max(4);
    unsafe {
        let post_opt = |ty: u32, pt: PointF| -> Result<()> {
            let ev = CGEventCreateMouseEvent(
                std::ptr::null_mut(),
                ty,
                CGPoint { x: pt.x, y: pt.y },
                K_CG_MOUSE_BUTTON_LEFT,
            );
            if ev.is_null() {
                return Err(AutomationError::transport("CGEventCreateMouseEvent failed"));
            }
            CGEventSetFlags(ev, K_CG_EVENT_FLAG_MASK_ALTERNATE);
            CGEventPost(K_CG_HID_EVENT_TAP, ev);
            CFRelease(ev);
            Ok(())
        };
        post_opt(K_CG_EVENT_MOUSE_MOVED, from)?;
        thread::sleep(Duration::from_millis(12));
        post_opt(K_CG_EVENT_LEFT_MOUSE_DOWN, from)?;
        thread::sleep(Duration::from_millis(16));
        for s in 1..=steps {
            let t = f64::from(s) / f64::from(steps);
            let pt = PointF::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
            post_opt(K_CG_EVENT_LEFT_MOUSE_DRAGGED, pt)?;
            thread::sleep(Duration::from_millis(12));
        }
        post_opt(K_CG_EVENT_LEFT_MOUSE_UP, to)?;
    }
    Ok(())
}

/// Returns the PID of a running macOS application by `kCGWindowOwnerName`.
pub(crate) fn pid_by_owner_name(owner_name: &str) -> Option<u32> {
    find_pid_by_owner_name(owner_name)
}

/// Finds the PID of a running macOS application by `kCGWindowOwnerName` and activates it via AXUIElement.
pub(crate) fn focus_app_by_name(owner_name: &str) {
    if let Some(pid) = find_pid_by_owner_name(owner_name) {
        let _ = MacOsBackend.focus_window_for_pid(pid);
    }
}

fn find_pid_by_owner_name(owner_name: &str) -> Option<u32> {
    unsafe {
        let list = CGWindowListCopyWindowInfo(
            K_CG_WINDOW_LIST_OPTION_ON_SCREEN_ONLY | K_CG_WINDOW_LIST_EXCLUDE_DESKTOP_ELEMENTS,
            0,
        );
        if list.is_null() {
            return None;
        }
        let _owned = CfOwned(list);
        let count = CFArrayGetCount(list);
        for i in 0..count {
            let dict = CFArrayGetValueAtIndex(list, i);
            if dict.is_null() {
                continue;
            }
            if dict_string(dict, "kCGWindowOwnerName").as_deref() == Some(owner_name) {
                if let Some(pid) = dict_i64(dict, "kCGWindowOwnerPID") {
                    if pid > 0 {
                        return Some(pid as u32);
                    }
                }
            }
        }
    }
    None
}

unsafe fn ax_copy_attr(el: AXUIElementRef, name: &str) -> Option<CfOwned> {
    let k = cf_str(name);
    let mut val: CFTypeRef = std::ptr::null();
    if AXUIElementCopyAttributeValue(el, k.0, &mut val) == 0 && !val.is_null() {
        Some(CfOwned(val))
    } else {
        None
    }
}

unsafe fn ax_rect(el: AXUIElementRef) -> Option<OsWindowRect> {
    let pos_val = ax_copy_attr(el, "AXPosition")?;
    let size_val = ax_copy_attr(el, "AXSize")?;
    let mut pt = CGPoint::default();
    let mut sz = CGSize::default();
    if AXValueGetValue(pos_val.0, K_AX_VALUE_CGPOINT_TYPE, (&mut pt as *mut CGPoint).cast()) != 0
        && AXValueGetValue(size_val.0, K_AX_VALUE_CGSIZE_TYPE, (&mut sz as *mut CGSize).cast()) != 0
    {
        Some(OsWindowRect {
            x: pt.x,
            y: pt.y,
            width: sz.width,
            height: sz.height,
            input_scale: 1.0,
        })
    } else {
        None
    }
}

/// Queries the screen-space iOS device canvas rectangle of `Simulator.app` in macOS DIPs using
/// native `CGWindowListCopyWindowInfo` + `AXUIElement` inspection (zero AppleScript).
pub(crate) fn simulator_window_rect(device_name: Option<&str>) -> Result<OsWindowRect> {
    let mut matched_pid: Option<u32> = None;
    let mut fallback_cg_rect: Option<OsWindowRect> = None;

    unsafe {
        let list = CGWindowListCopyWindowInfo(
            K_CG_WINDOW_LIST_OPTION_ON_SCREEN_ONLY | K_CG_WINDOW_LIST_EXCLUDE_DESKTOP_ELEMENTS,
            0,
        );
        if !list.is_null() {
            let _owned = CfOwned(list);
            let count = CFArrayGetCount(list);
            for i in 0..count {
                let dict = CFArrayGetValueAtIndex(list, i);
                if dict.is_null() {
                    continue;
                }
                if dict_string(dict, "kCGWindowOwnerName").as_deref() != Some("Simulator") {
                    continue;
                }
                if dict_i64(dict, "kCGWindowLayer").unwrap_or(0) != 0 {
                    continue;
                }
                let Some(rect) = dict_bounds(dict) else {
                    continue;
                };
                if rect.size.width < 120.0 || rect.size.height < 200.0 {
                    continue;
                }
                let title = dict_string(dict, "kCGWindowName").unwrap_or_default();
                let title_matches = device_name
                    .filter(|n| !n.is_empty())
                    .is_none_or(|n| title.contains(n));
                if title_matches || fallback_cg_rect.is_none() {
                    matched_pid = dict_i64(dict, "kCGWindowOwnerPID").map(|p| p as u32);
                    // Exclude standard 28pt macOS Simulator titlebar as clean baseline.
                    fallback_cg_rect = Some(OsWindowRect {
                        x: rect.origin.x,
                        y: rect.origin.y + 28.0,
                        width: rect.size.width,
                        height: (rect.size.height - 28.0).max(1.0),
                        input_scale: 1.0,
                    });
                    if title_matches {
                        break;
                    }
                }
            }
        }
    }

    // Refine with the exact AXGroup device-screen element inside Simulator.app when Accessibility
    // exposes it (accounts for bezels or scaled Simulator windows accurately).
    if let Some(pid) = matched_pid {
        unsafe {
            let app = AXUIElementCreateApplication(pid as i32);
            if !app.is_null() {
                let _owned_app = CfOwned(app.cast());
                if let Some(wins) = ax_copy_attr(app, "AXWindows") {
                    let wcount = CFArrayGetCount(wins.0);
                    for wi in 0..wcount {
                        let win = CFArrayGetValueAtIndex(wins.0, wi) as AXUIElementRef;
                        if win.is_null() {
                            continue;
                        }
                        if let Some(want) = device_name.filter(|n| !n.is_empty()) {
                            let title = ax_copy_attr(win, "AXTitle")
                                .and_then(|v| cf_string_to_rust(v.0))
                                .unwrap_or_default();
                            if !title.contains(want) {
                                continue;
                            }
                        }
                        if let Some(children) = ax_copy_attr(win, "AXChildren") {
                            let ccount = CFArrayGetCount(children.0);
                            let mut best: Option<OsWindowRect> = None;
                            for ci in 0..ccount {
                                let child = CFArrayGetValueAtIndex(children.0, ci) as AXUIElementRef;
                                if child.is_null() {
                                    continue;
                                }
                                let role = ax_copy_attr(child, "AXRole")
                                    .and_then(|v| cf_string_to_rust(v.0))
                                    .unwrap_or_default();
                                if role == "AXGroup" {
                                    if let Some(r) = ax_rect(child) {
                                        if r.width > 120.0
                                            && r.height > 200.0
                                            && best.is_none_or(|b| r.width * r.height > b.width * b.height)
                                        {
                                            best = Some(r);
                                        }
                                    }
                                }
                            }
                            if let Some(canvas) = best {
                                return Ok(canvas);
                            }
                        }
                    }
                }
            }
        }
    }

    fallback_cg_rect.ok_or_else(|| {
        AutomationError::unsupported(
            "Simulator.app window not found on screen (launch Simulator or boot a simulator device)",
        )
    })
}

fn macos_virtual_keycode(key: &str) -> Option<u16> {
    Some(match key {
        "Return" | "Enter" => 36,
        "Tab" => 48,
        "Space" | " " => 49,
        "BackSpace" | "Backspace" | "Back" => 51,
        "Escape" | "Esc" => 53,
        "Delete" => 117,
        "Home" => 115,
        "End" => 119,
        "PageUp" => 116,
        "PageDown" => 121,
        "Left" | "ArrowLeft" => 123,
        "Right" | "ArrowRight" => 124,
        "Down" | "ArrowDown" => 125,
        "Up" | "ArrowUp" => 126,
        "a" | "A" => 0,
        "s" | "S" => 1,
        "d" | "D" => 2,
        "f" | "F" => 3,
        "h" | "H" => 4,
        "g" | "G" => 5,
        "z" | "Z" => 6,
        "x" | "X" => 7,
        "c" | "C" => 8,
        "v" | "V" => 9,
        "b" | "B" => 11,
        "q" | "Q" => 12,
        "w" | "W" => 13,
        "e" | "E" => 14,
        "r" | "R" => 15,
        "y" | "Y" => 16,
        "t" | "T" => 17,
        "1" => 18,
        "2" => 19,
        "3" => 20,
        "4" => 21,
        "6" => 22,
        "5" => 23,
        "9" => 25,
        "7" => 26,
        "8" => 28,
        "0" => 29,
        "o" | "O" => 31,
        "u" | "U" => 32,
        "i" | "I" => 34,
        "p" | "P" => 35,
        "l" | "L" => 37,
        "j" | "J" => 38,
        "k" | "K" => 40,
        "n" | "N" => 45,
        "m" | "M" => 46,
        "-" | "Minus" => 27,
        "=" | "Equal" => 24,
        "[" | "BracketLeft" => 33,
        "]" | "BracketRight" => 30,
        "\\" | "Backslash" => 42,
        ";" | "Semicolon" => 41,
        "'" | "Quote" => 39,
        "," | "Comma" => 43,
        "." | "Period" => 47,
        "/" | "Slash" => 44,
        "`" | "Grave" => 50,
        "F1" => 122,
        "F2" => 120,
        "F3" => 99,
        "F4" => 118,
        "F5" => 96,
        "F6" => 97,
        "F7" => 98,
        "F8" => 100,
        "F9" => 101,
        "F10" => 109,
        "F11" => 103,
        "F12" => 111,
        "Shift" | "ShiftLeft" => 56,
        "Control" | "Ctrl" => 59,
        "Alt" | "Option" => 58,
        "Meta" | "Command" | "Cmd" => 55,
        _ => return None,
    })
}
