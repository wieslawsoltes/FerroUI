//! Windows OS-level interaction via Win32 `SendInput` and desktop `BitBlt` capture.

use crate::annotation::ImageBuffer;
use crate::error::{AutomationError, Result};
use crate::os::OsInteraction;
use crate::protocol::{MouseButton, PointF};
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, GetDC,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, SRCCOPY,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN,
    MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK, MOUSEINPUT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXSCREEN, SM_CXVIRTUALSCREEN, SM_CYSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

/// Windows native OS backend.
pub struct WindowsOsBackend;

impl OsInteraction for WindowsOsBackend {
    fn backend_name(&self) -> &'static str {
        "windows-sendinput"
    }

    fn check_ready(&self) -> Result<()> {
        let w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        let h = unsafe { GetSystemMetrics(SM_CYSCREEN) };
        if w <= 0 || h <= 0 {
            return Err(AutomationError::unsupported("no active Windows desktop"));
        }
        Ok(())
    }

    fn mouse_move(&self, point: PointF) -> Result<()> {
        let (dx, dy) = to_absolute(point);
        send_mouse(dx, dy, MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK)
    }

    fn mouse_click(&self, point: PointF, button: MouseButton) -> Result<()> {
        self.mouse_move(point)?;
        let (down, up) = match button {
            MouseButton::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
            MouseButton::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
            _ => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
        };
        let (dx, dy) = to_absolute(point);
        send_mouse(dx, dy, down | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK)?;
        send_mouse(dx, dy, up | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK)
    }

    fn type_text(&self, text: &str) -> Result<()> {
        let mut inputs: Vec<INPUT> = Vec::new();
        for unit in text.encode_utf16() {
            for flags in [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP] {
                inputs.push(INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: 0,
                            wScan: unit,
                            dwFlags: flags,
                            time: 0,
                            dwExtraInfo: 0,
                        },
                    },
                });
            }
        }
        if inputs.is_empty() {
            return Ok(());
        }
        let sent = unsafe {
            SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                size_of::<INPUT>() as i32,
            )
        };
        if sent != inputs.len() as u32 {
            return Err(AutomationError::transport("Win32 SendInput keyboard failed"));
        }
        Ok(())
    }

    fn capture_screen(&self) -> Result<ImageBuffer> {
        unsafe {
            let width = GetSystemMetrics(SM_CXSCREEN);
            let height = GetSystemMetrics(SM_CYSCREEN);
            if width <= 0 || height <= 0 {
                return Err(AutomationError::unsupported("empty Windows screen"));
            }
            let screen_dc = GetDC(std::ptr::null_mut());
            if screen_dc.is_null() {
                return Err(AutomationError::transport("GetDC(screen) failed"));
            }
            let mem_dc = CreateCompatibleDC(screen_dc);
            let mut info: BITMAPINFO = zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..zeroed()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bmp = CreateDIBSection(
                mem_dc,
                &info,
                DIB_RGB_COLORS,
                &mut bits,
                std::ptr::null_mut(),
                0,
            );
            let result = if mem_dc.is_null() || bmp.is_null() || bits.is_null() {
                Err(AutomationError::transport("CreateDIBSection failed"))
            } else {
                let prev = SelectObject(mem_dc, bmp);
                let ok = BitBlt(mem_dc, 0, 0, width, height, screen_dc, 0, 0, SRCCOPY) != 0;
                GdiFlush();
                let count = (width as usize) * (height as usize);
                let raw = std::slice::from_raw_parts(bits as *const u8, count * 4);
                let mut pixels = vec![0u8; count * 4];
                for (dst, src) in pixels.chunks_exact_mut(4).zip(raw.chunks_exact(4)) {
                    // BGRA -> RGBA
                    dst[0] = src[2];
                    dst[1] = src[1];
                    dst[2] = src[0];
                    dst[3] = 255;
                }
                SelectObject(mem_dc, prev);
                if ok {
                    Ok(ImageBuffer {
                        width: width as u32,
                        height: height as u32,
                        pixels,
                    })
                } else {
                    Err(AutomationError::transport("BitBlt screen capture failed"))
                }
            };
            if !bmp.is_null() {
                DeleteObject(bmp);
            }
            if !mem_dc.is_null() {
                DeleteDC(mem_dc);
            }
            ReleaseDC(std::ptr::null_mut(), screen_dc);
            result
        }
    }
}

fn to_absolute(point: PointF) -> (i32, i32) {
    unsafe {
        let vx = f64::from(GetSystemMetrics(SM_XVIRTUALSCREEN));
        let vy = f64::from(GetSystemMetrics(SM_YVIRTUALSCREEN));
        let vw = f64::from(GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1));
        let vh = f64::from(GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1));
        let dx = (((point.x - vx) * 65535.0) / vw).round() as i32;
        let dy = (((point.y - vy) * 65535.0) / vh).round() as i32;
        (dx, dy)
    }
}

fn send_mouse(dx: i32, dy: i32, flags: u32) -> Result<()> {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let sent = unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) };
    if sent != 1 {
        return Err(AutomationError::transport("Win32 SendInput mouse failed"));
    }
    Ok(())
}
