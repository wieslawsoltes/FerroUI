//! macOS OS-level interaction via CoreGraphics (`CGEventPost`), Accessibility trust check
//! (`AXIsProcessTrusted`), and `screencapture`.

use crate::annotation::ImageBuffer;
use crate::error::{AutomationError, Result};
use crate::os::OsInteraction;
use crate::protocol::{MouseButton, PointF};
use std::ffi::c_void;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

#[repr(C)]
#[derive(Clone, Copy)]
struct CGPoint {
    x: f64,
    y: f64,
}

type CGEventRef = *mut c_void;
type CGEventSourceRef = *mut c_void;

const K_CG_HID_EVENT_TAP: u32 = 0;
const K_CG_EVENT_LEFT_MOUSE_DOWN: u32 = 1;
const K_CG_EVENT_LEFT_MOUSE_UP: u32 = 2;
const K_CG_EVENT_RIGHT_MOUSE_DOWN: u32 = 3;
const K_CG_EVENT_RIGHT_MOUSE_UP: u32 = 4;
const K_CG_EVENT_MOUSE_MOVED: u32 = 5;
const K_CG_EVENT_OTHER_MOUSE_DOWN: u32 = 25;
const K_CG_EVENT_OTHER_MOUSE_UP: u32 = 26;
const K_CG_MOUSE_BUTTON_LEFT: u32 = 0;
const K_CG_MOUSE_BUTTON_RIGHT: u32 = 1;
const K_CG_MOUSE_BUTTON_CENTER: u32 = 2;

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> u8;
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventCreateMouseEvent(
        source: CGEventSourceRef,
        mouse_type: u32,
        mouse_cursor_position: CGPoint,
        mouse_button: u32,
    ) -> CGEventRef;
    fn CGEventCreateKeyboardEvent(
        source: CGEventSourceRef,
        virtual_key: u16,
        key_down: u8,
    ) -> CGEventRef;
    fn CGEventKeyboardSetUnicodeString(
        event: CGEventRef,
        string_length: usize,
        unicode_string: *const u16,
    );
    fn CGEventPost(tap: u32, event: CGEventRef);
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(cf: *const c_void);
}

/// macOS native OS backend.
pub struct MacOsBackend;

impl OsInteraction for MacOsBackend {
    fn backend_name(&self) -> &'static str {
        "macos-cgevent"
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

    fn mouse_move(&self, point: PointF) -> Result<()> {
        self.check_ready()?;
        let pt = CGPoint { x: point.x, y: point.y };
        unsafe {
            let ev = CGEventCreateMouseEvent(
                std::ptr::null_mut(),
                K_CG_EVENT_MOUSE_MOVED,
                pt,
                K_CG_MOUSE_BUTTON_LEFT,
            );
            if ev.is_null() {
                return Err(AutomationError::transport("CGEventCreateMouseEvent failed"));
            }
            CGEventPost(K_CG_HID_EVENT_TAP, ev);
            CFRelease(ev);
        }
        Ok(())
    }

    fn mouse_click(&self, point: PointF, button: MouseButton) -> Result<()> {
        self.check_ready()?;
        let (down_ty, up_ty, btn) = match button {
            MouseButton::Right => (
                K_CG_EVENT_RIGHT_MOUSE_DOWN,
                K_CG_EVENT_RIGHT_MOUSE_UP,
                K_CG_MOUSE_BUTTON_RIGHT,
            ),
            MouseButton::Middle => (
                K_CG_EVENT_OTHER_MOUSE_DOWN,
                K_CG_EVENT_OTHER_MOUSE_UP,
                K_CG_MOUSE_BUTTON_CENTER,
            ),
            _ => (
                K_CG_EVENT_LEFT_MOUSE_DOWN,
                K_CG_EVENT_LEFT_MOUSE_UP,
                K_CG_MOUSE_BUTTON_LEFT,
            ),
        };
        let pt = CGPoint { x: point.x, y: point.y };
        unsafe {
            for ty in [K_CG_EVENT_MOUSE_MOVED, down_ty, up_ty] {
                let ev = CGEventCreateMouseEvent(std::ptr::null_mut(), ty, pt, btn);
                if ev.is_null() {
                    return Err(AutomationError::transport("CGEventCreateMouseEvent failed"));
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
                        return Err(AutomationError::transport("CGEventCreateKeyboardEvent failed"));
                    }
                    CGEventKeyboardSetUnicodeString(ev, units.len(), units.as_ptr());
                    CGEventPost(K_CG_HID_EVENT_TAP, ev);
                    CFRelease(ev);
                }
            }
            thread::sleep(Duration::from_millis(4));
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
}
