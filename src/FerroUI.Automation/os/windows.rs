//! Windows OS-level interaction via Win32 `SendInput`, HWND discovery/focus, desktop `BitBlt`,
//! and `PrintWindow` (`PW_RENDERFULLCONTENT`) window capture fallback.

use crate::annotation::ImageBuffer;
use crate::error::{AutomationError, Result};
use crate::os::{OsInteraction, OsWindowRect};
use crate::protocol::{Modifiers, MouseButton, PointF};
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::thread;
use std::time::Duration;
use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, ClientToScreen, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject,
    GdiFlush, GetDC, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, SRCCOPY,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE,
    MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL,
    MOUSEINPUT, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT,
    VK_LWIN, VK_MENU, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClientRect, GetSystemMetrics, GetWindowRect, GetWindowThreadProcessId,
    IsWindowVisible, SetForegroundWindow, ShowWindow, SM_CXSCREEN, SM_CXVIRTUALSCREEN, SM_CYSCREEN,
    SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_RESTORE,
};

#[link(name = "user32")]
extern "system" {
    fn PrintWindow(hwnd: HWND, hdc_blt: *mut c_void, flags: u32) -> BOOL;
    fn SetProcessDpiAwarenessContext(value: isize) -> BOOL;
}

const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: isize = -4;
const PW_RENDERFULLCONTENT: u32 = 0x0000_0002;
const WHEEL_DELTA: i32 = 120;

/// Opts the host test process into Per-Monitor DPI Awareness v2 so `GetSystemMetrics`,
/// `SendInput`, `BitBlt`, and `ClientToScreen` operate in true physical virtual-screen pixels
/// matching DPI-aware FerroUI desktop applications (never Windows DPI-virtualized coordinates).
fn ensure_dpi_aware() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    });
}

/// Windows native OS backend.
pub struct WindowsOsBackend;

impl OsInteraction for WindowsOsBackend {
    fn backend_name(&self) -> &'static str {
        "windows-sendinput"
    }

    fn check_ready(&self) -> Result<()> {
        ensure_dpi_aware();
        let w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        let h = unsafe { GetSystemMetrics(SM_CYSCREEN) };
        if w <= 0 || h <= 0 {
            return Err(AutomationError::unsupported("no active Windows desktop"));
        }
        Ok(())
    }

    fn mouse_move(&self, point: PointF) -> Result<()> {
        let (dx, dy) = to_absolute(point);
        send_mouse(
            dx,
            dy,
            0,
            MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
        )
    }

    fn mouse_click(&self, point: PointF, button: MouseButton) -> Result<()> {
        self.mouse_move(point)?;
        thread::sleep(Duration::from_millis(8));
        let (down, up) = button_flags(button);
        let (dx, dy) = to_absolute(point);
        send_mouse(dx, dy, 0, down | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK)?;
        thread::sleep(Duration::from_millis(12));
        send_mouse(dx, dy, 0, up | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK)
    }

    fn mouse_drag(
        &self,
        from: PointF,
        to: PointF,
        button: MouseButton,
        steps: u32,
    ) -> Result<()> {
        let (down, up) = button_flags(button);
        let steps = steps.max(2);
        let (fx, fy) = to_absolute(from);
        send_mouse(
            fx,
            fy,
            0,
            MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
        )?;
        thread::sleep(Duration::from_millis(10));
        send_mouse(fx, fy, 0, down | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK)?;
        thread::sleep(Duration::from_millis(12));
        for s in 1..=steps {
            let t = f64::from(s) / f64::from(steps);
            let pt = PointF::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
            let (dx, dy) = to_absolute(pt);
            send_mouse(
                dx,
                dy,
                0,
                MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
            )?;
            thread::sleep(Duration::from_millis(10));
        }
        let (tx, ty) = to_absolute(to);
        send_mouse(tx, ty, 0, up | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK)
    }

    fn mouse_wheel(&self, point: PointF, delta_x: f64, delta_y: f64) -> Result<()> {
        self.mouse_move(point)?;
        thread::sleep(Duration::from_millis(8));
        let (dx, dy) = to_absolute(point);
        if delta_y.abs() > 0.01 {
            let data = (delta_y * f64::from(WHEEL_DELTA)).round() as i32 as u32;
            send_mouse(
                dx,
                dy,
                data,
                MOUSEEVENTF_WHEEL | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
            )?;
        }
        if delta_x.abs() > 0.01 {
            let data = (delta_x * f64::from(WHEEL_DELTA)).round() as i32 as u32;
            send_mouse(
                dx,
                dy,
                data,
                MOUSEEVENTF_HWHEEL | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
            )?;
        }
        Ok(())
    }

    fn key_press(&self, key: &str, modifiers: Modifiers) -> Result<()> {
        let vk = win32_vk(key).ok_or_else(|| {
            AutomationError::invalid_input(format!("unsupported Win32 virtual key '{key}'"))
        })?;
        let mut inputs: Vec<INPUT> = Vec::new();
        let mut mod_vks = Vec::new();
        if modifiers.ctrl {
            mod_vks.push(VK_CONTROL);
        }
        if modifiers.alt {
            mod_vks.push(VK_MENU);
        }
        if modifiers.shift {
            mod_vks.push(VK_SHIFT);
        }
        if modifiers.meta {
            mod_vks.push(VK_LWIN);
        }
        for &m in &mod_vks {
            inputs.push(vk_input(m, 0));
        }
        inputs.push(vk_input(vk, 0));
        inputs.push(vk_input(vk, KEYEVENTF_KEYUP));
        for &m in mod_vks.iter().rev() {
            inputs.push(vk_input(m, KEYEVENTF_KEYUP));
        }
        let sent = unsafe {
            SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                size_of::<INPUT>() as i32,
            )
        };
        if sent != inputs.len() as u32 {
            return Err(AutomationError::transport("Win32 SendInput key_press failed"));
        }
        Ok(())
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
        ensure_dpi_aware();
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
            let res = capture_dc_dib(screen_dc, width, height, |mem_dc| {
                BitBlt(mem_dc, 0, 0, width, height, screen_dc, 0, 0, SRCCOPY) != 0
            });
            ReleaseDC(std::ptr::null_mut(), screen_dc);
            res
        }
    }

    fn capture_window_for_pid(&self, pid: u32) -> Result<ImageBuffer> {
        let hwnd = find_hwnd_for_pid(pid).ok_or_else(|| {
            AutomationError::unsupported(format!("no visible Win32 window for pid {pid}"))
        })?;
        unsafe {
            let mut rc: RECT = zeroed();
            if GetWindowRect(hwnd, &mut rc) == 0 {
                return self.capture_screen();
            }
            let width = rc.right - rc.left;
            let height = rc.bottom - rc.top;
            if width <= 0 || height <= 0 {
                return self.capture_screen();
            }
            let win_dc = GetDC(hwnd);
            if win_dc.is_null() {
                return self.capture_screen();
            }
            let res = capture_dc_dib(win_dc, width, height, |mem_dc| {
                PrintWindow(hwnd, mem_dc, PW_RENDERFULLCONTENT) != 0
                    || PrintWindow(hwnd, mem_dc, 0) != 0
            });
            ReleaseDC(hwnd, win_dc);
            res.or_else(|_| self.capture_screen())
        }
    }

    fn window_rect_for_pid(&self, pid: u32) -> Result<OsWindowRect> {
        ensure_dpi_aware();
        let hwnd = find_hwnd_for_pid(pid).ok_or_else(|| {
            AutomationError::unsupported(format!("no visible Win32 window for pid {pid}"))
        })?;
        unsafe {
            let mut rc: RECT = zeroed();
            if GetClientRect(hwnd, &mut rc) == 0 {
                return Err(AutomationError::transport("GetClientRect failed"));
            }
            let mut origin = POINT { x: 0, y: 0 };
            if ClientToScreen(hwnd, &mut origin) == 0 {
                return Err(AutomationError::transport("ClientToScreen failed"));
            }
            Ok(OsWindowRect {
                x: f64::from(origin.x),
                y: f64::from(origin.y),
                width: f64::from(rc.right - rc.left),
                height: f64::from(rc.bottom - rc.top),
                input_scale: 1.0,
            })
        }
    }

    fn focus_window_for_pid(&self, pid: u32) -> Result<()> {
        if let Some(hwnd) = find_hwnd_for_pid(pid) {
            unsafe {
                let _ = ShowWindow(hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(hwnd);
            }
            thread::sleep(Duration::from_millis(120));
        }
        Ok(())
    }
}

unsafe fn capture_dc_dib(
    src_dc: *mut c_void,
    width: i32,
    height: i32,
    blit: impl FnOnce(*mut c_void) -> bool,
) -> Result<ImageBuffer> {
    let mem_dc = CreateCompatibleDC(src_dc);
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
        let ok = blit(mem_dc);
        GdiFlush();
        let count = (width as usize) * (height as usize);
        let raw = std::slice::from_raw_parts(bits as *const u8, count * 4);
        let mut pixels = vec![0u8; count * 4];
        for (dst, src) in pixels.chunks_exact_mut(4).zip(raw.chunks_exact(4)) {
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
            Err(AutomationError::transport("Win32 screen/window capture failed"))
        }
    };
    if !bmp.is_null() {
        DeleteObject(bmp);
    }
    if !mem_dc.is_null() {
        DeleteDC(mem_dc);
    }
    result
}

struct EnumSearch {
    target_pid: u32,
    found: HWND,
}

unsafe extern "system" fn enum_windows_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let state = &mut *(lparam as *mut EnumSearch);
    if IsWindowVisible(hwnd) == 0 {
        return 1;
    }
    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if pid == state.target_pid {
        let mut rc: RECT = zeroed();
        if GetWindowRect(hwnd, &mut rc) != 0 && (rc.right - rc.left) > 32 && (rc.bottom - rc.top) > 32
        {
            state.found = hwnd;
            return 0;
        }
    }
    1
}

fn find_hwnd_for_pid(pid: u32) -> Option<HWND> {
    let mut state = EnumSearch {
        target_pid: pid,
        found: std::ptr::null_mut(),
    };
    unsafe {
        let _ = EnumWindows(Some(enum_windows_cb), &mut state as *mut EnumSearch as LPARAM);
    }
    if state.found.is_null() {
        None
    } else {
        Some(state.found)
    }
}

fn button_flags(button: MouseButton) -> (u32, u32) {
    match button {
        MouseButton::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
        MouseButton::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
        _ => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
    }
}

fn vk_input(vk: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn win32_vk(key: &str) -> Option<u16> {
    Some(match key {
        "Return" | "Enter" => VK_RETURN,
        "Escape" | "Esc" => VK_ESCAPE,
        "Tab" => VK_TAB,
        "Space" | " " => VK_SPACE,
        "BackSpace" | "Backspace" | "Back" => VK_BACK,
        "Delete" => VK_DELETE,
        "Home" => VK_HOME,
        "End" => VK_END,
        "PageUp" => VK_PRIOR,
        "PageDown" => VK_NEXT,
        "Left" | "ArrowLeft" => VK_LEFT,
        "Right" | "ArrowRight" => VK_RIGHT,
        "Up" | "ArrowUp" => VK_UP,
        "Down" | "ArrowDown" => VK_DOWN,
        s if s.len() == 1 => {
            let ch = s.chars().next().unwrap().to_ascii_uppercase();
            if ch.is_ascii_alphanumeric() {
                ch as u16
            } else {
                return None;
            }
        }
        _ => return None,
    })
}

fn to_absolute(point: PointF) -> (i32, i32) {
    ensure_dpi_aware();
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

fn send_mouse(dx: i32, dy: i32, mouse_data: u32, flags: u32) -> Result<()> {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: mouse_data,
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
