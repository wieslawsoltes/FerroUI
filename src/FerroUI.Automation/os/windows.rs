//! Full Windows OS-level automation driver via pure Win32 FFI:
//! - Per-Monitor DPI Awareness v2 (`SetProcessDpiAwarenessContext`)
//! - Real OS mouse/keyboard/drag/wheel/chords/Unicode via `SendInput` (5 mouse buttons + F1-F12)
//! - Real OS multi-touch & pinch via `InitializeTouchInjection` + `InjectTouchInput` (`POINTER_TOUCH_INFO`)
//! - Full OS window enumeration & management (`EnumWindows`, `SetWindowPos`, `ShowWindow`, `WM_CLOSE`)
//! - Pure Win32 `CF_UNICODETEXT` system clipboard (`OpenClipboard`/`GetClipboardData`/`SetClipboardData`)
//! - Native Win32 dialog (`#32770`) button discovery & `BM_CLICK` + HWND accessibility tree dump
//! - Native desktop `BitBlt` + per-window `PrintWindow` (`PW_RENDERFULLCONTENT`) capture

use crate::annotation::ImageBuffer;
use crate::error::{AutomationError, Result};
use crate::os::{OsCapabilities, OsInteraction, OsScreenInfo, OsWindowInfo, OsWindowRect};
use crate::protocol::{Modifiers, MouseButton, PointF};
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::sync::atomic::{AtomicBool, Ordering};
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
    MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, MOUSEINPUT, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN,
    VK_END, VK_ESCAPE, VK_F1, VK_F10, VK_F11, VK_F12, VK_F2, VK_F3, VK_F4, VK_F5, VK_F6, VK_F7,
    VK_F8, VK_F9, VK_HOME, VK_LEFT, VK_LWIN, VK_MENU, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT,
    VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClientRect, GetSystemMetrics, GetWindowRect, GetWindowThreadProcessId,
    IsWindowVisible, SetForegroundWindow, ShowWindow, SM_CXSCREEN, SM_CXVIRTUALSCREEN, SM_CYSCREEN,
    SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE,
};

const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: isize = -4;
const PW_RENDERFULLCONTENT: u32 = 0x0000_0002;
const WHEEL_DELTA: i32 = 120;
const XBUTTON1_DATA: u32 = 0x0001;
const XBUTTON2_DATA: u32 = 0x0002;
const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOZORDER: u32 = 0x0004;
const WM_CLOSE: u32 = 0x0010;
const BM_CLICK: u32 = 0x00F5;
const CF_UNICODETEXT: u32 = 13;
const GMEM_MOVEABLE: u32 = 0x0002;

const PT_TOUCH: u32 = 2;
const TOUCH_FEEDBACK_DEFAULT: u32 = 0x1;
const TOUCH_MASK_CONTACTAREA: u32 = 0x0000_0001;
const TOUCH_MASK_ORIENTATION: u32 = 0x0000_0002;
const TOUCH_MASK_PRESSURE: u32 = 0x0000_0004;
const POINTER_FLAG_INRANGE: u32 = 0x0000_0002;
const POINTER_FLAG_INCONTACT: u32 = 0x0000_0004;
const POINTER_FLAG_DOWN: u32 = 0x0001_0000;
const POINTER_FLAG_UPDATE: u32 = 0x0002_0000;
const POINTER_FLAG_UP: u32 = 0x0004_0000;

#[repr(C)]
#[derive(Clone, Copy)]
struct PointerInfo {
    pointer_type: u32,
    pointer_id: u32,
    frame_id: u32,
    pointer_flags: u32,
    source_device: *mut c_void,
    hwnd_target: HWND,
    pt_pixel_location: POINT,
    pt_himetric_location: POINT,
    pt_pixel_location_raw: POINT,
    pt_himetric_location_raw: POINT,
    dw_time: u32,
    history_count: u32,
    input_data: i32,
    dw_key_states: u32,
    performance_count: u64,
    button_change_type: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct PointerTouchInfo {
    pointer_info: PointerInfo,
    touch_flags: u32,
    touch_mask: u32,
    rc_contact: RECT,
    rc_contact_raw: RECT,
    orientation: u32,
    pressure: u32,
}

#[link(name = "user32")]
extern "system" {
    fn PrintWindow(hwnd: HWND, hdc_blt: *mut c_void, flags: u32) -> BOOL;
    fn SetProcessDpiAwarenessContext(value: isize) -> BOOL;
    fn GetDpiForSystem() -> u32;
    fn GetWindowTextW(hwnd: HWND, lp_string: *mut u16, max_count: i32) -> i32;
    fn GetClassNameW(hwnd: HWND, lp_class_name: *mut u16, max_count: i32) -> i32;
    fn GetForegroundWindow() -> HWND;
    fn IsIconic(hwnd: HWND) -> BOOL;
    fn SetWindowPos(
        hwnd: HWND,
        hwnd_insert_after: HWND,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> BOOL;
    fn PostMessageW(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> BOOL;
    fn SendMessageW(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn EnumChildWindows(
        hwnd_parent: HWND,
        lp_enum_func: Option<unsafe extern "system" fn(HWND, LPARAM) -> BOOL>,
        lparam: LPARAM,
    ) -> BOOL;
    fn OpenClipboard(hwnd_new_owner: HWND) -> BOOL;
    fn CloseClipboard() -> BOOL;
    fn EmptyClipboard() -> BOOL;
    fn GetClipboardData(format: u32) -> *mut c_void;
    fn SetClipboardData(format: u32, mem: *mut c_void) -> *mut c_void;
    fn InitializeTouchInjection(max_count: u32, mode: u32) -> BOOL;
    fn InjectTouchInput(count: u32, contacts: *const PointerTouchInfo) -> BOOL;
}

#[link(name = "kernel32")]
extern "system" {
    fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
    fn GlobalLock(mem: *mut c_void) -> *mut c_void;
    fn GlobalUnlock(mem: *mut c_void) -> BOOL;
    fn GlobalFree(mem: *mut c_void) -> *mut c_void;
}

/// Opts the host test process into Per-Monitor DPI Awareness v2 so `GetSystemMetrics`,
/// `SendInput`, `BitBlt`, `InjectTouchInput`, and `ClientToScreen` operate in true physical
/// virtual-screen pixels matching DPI-aware FerroUI desktop applications.
fn ensure_dpi_aware() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    });
}

fn ensure_touch_injection() -> bool {
    static INIT: std::sync::Once = std::sync::Once::new();
    static READY: AtomicBool = AtomicBool::new(false);
    INIT.call_once(|| unsafe {
        if InitializeTouchInjection(10, TOUCH_FEEDBACK_DEFAULT) != 0 {
            READY.store(true, Ordering::Release);
        }
    });
    READY.load(Ordering::Acquire)
}

fn make_touch_contact(id: u32, pt: PointF, flags: u32) -> PointerTouchInfo {
    let x = pt.x.round() as i32;
    let y = pt.y.round() as i32;
    let mut info: PointerTouchInfo = unsafe { zeroed() };
    info.pointer_info.pointer_type = PT_TOUCH;
    info.pointer_info.pointer_id = id;
    info.pointer_info.pointer_flags = flags;
    info.pointer_info.pt_pixel_location = POINT { x, y };
    info.touch_mask = TOUCH_MASK_CONTACTAREA | TOUCH_MASK_ORIENTATION | TOUCH_MASK_PRESSURE;
    info.rc_contact = RECT {
        left: x - 4,
        top: y - 4,
        right: x + 4,
        bottom: y + 4,
    };
    info.orientation = 90;
    info.pressure = 32_000;
    info
}

/// Windows native OS backend.
pub struct WindowsOsBackend;

impl OsInteraction for WindowsOsBackend {
    fn backend_name(&self) -> &'static str {
        "windows-sendinput"
    }

    fn capabilities(&self) -> OsCapabilities {
        OsCapabilities {
            mouse: true,
            keyboard: true,
            touch: true,
            multi_touch: true,
            window_management: true,
            clipboard: true,
            native_dialogs: true,
            accessibility_tree: true,
            appearance: false,
            orientation: false,
        }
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

    fn screen_info(&self) -> Result<OsScreenInfo> {
        ensure_dpi_aware();
        unsafe {
            let w = GetSystemMetrics(SM_CXSCREEN).max(0) as u32;
            let h = GetSystemMetrics(SM_CYSCREEN).max(0) as u32;
            let dpi = GetDpiForSystem().max(96);
            Ok(OsScreenInfo {
                width: w,
                height: h,
                scale: f64::from(dpi) / 96.0,
                orientation: if h > w {
                    "portrait".to_owned()
                } else {
                    "landscape".to_owned()
                },
            })
        }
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

    fn mouse_down(&self, point: PointF, button: MouseButton) -> Result<()> {
        let (down, _, mdata) = button_flags(button);
        let (dx, dy) = to_absolute(point);
        send_mouse(
            dx,
            dy,
            mdata,
            MOUSEEVENTF_MOVE | down | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
        )
    }

    fn mouse_up(&self, point: PointF, button: MouseButton) -> Result<()> {
        let (_, up, mdata) = button_flags(button);
        let (dx, dy) = to_absolute(point);
        send_mouse(
            dx,
            dy,
            mdata,
            MOUSEEVENTF_MOVE | up | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
        )
    }

    fn mouse_click(&self, point: PointF, button: MouseButton) -> Result<()> {
        self.mouse_move(point)?;
        thread::sleep(Duration::from_millis(8));
        let (down, up, mdata) = button_flags(button);
        let (dx, dy) = to_absolute(point);
        send_mouse(
            dx,
            dy,
            mdata,
            MOUSEEVENTF_MOVE | down | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
        )?;
        thread::sleep(Duration::from_millis(12));
        send_mouse(
            dx,
            dy,
            mdata,
            MOUSEEVENTF_MOVE | up | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
        )
    }

    fn mouse_drag(
        &self,
        from: PointF,
        to: PointF,
        button: MouseButton,
        steps: u32,
    ) -> Result<()> {
        let (down, up, mdata) = button_flags(button);
        let steps = steps.max(4);
        let (fx, fy) = to_absolute(from);
        send_mouse(
            fx,
            fy,
            0,
            MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
        )?;
        thread::sleep(Duration::from_millis(18));
        send_mouse(
            fx,
            fy,
            mdata,
            MOUSEEVENTF_MOVE | down | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
        )?;
        thread::sleep(Duration::from_millis(24));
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
            thread::sleep(Duration::from_millis(16));
        }
        let (tx, ty) = to_absolute(to);
        send_mouse(
            tx,
            ty,
            mdata,
            MOUSEEVENTF_MOVE | up | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
        )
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

    fn key_down(&self, key: &str) -> Result<()> {
        let vk = win32_vk(key).ok_or_else(|| {
            AutomationError::invalid_input(format!("unsupported Win32 virtual key '{key}'"))
        })?;
        let input = vk_input(vk, 0);
        let sent = unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) };
        if sent != 1 {
            return Err(AutomationError::transport("Win32 SendInput key_down failed"));
        }
        Ok(())
    }

    fn key_up(&self, key: &str) -> Result<()> {
        let vk = win32_vk(key).ok_or_else(|| {
            AutomationError::invalid_input(format!("unsupported Win32 virtual key '{key}'"))
        })?;
        let input = vk_input(vk, KEYEVENTF_KEYUP);
        let sent = unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) };
        if sent != 1 {
            return Err(AutomationError::transport("Win32 SendInput key_up failed"));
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

    fn touch_tap(&self, point: PointF) -> Result<()> {
        ensure_dpi_aware();
        if ensure_touch_injection() {
            let down = make_touch_contact(
                0,
                point,
                POINTER_FLAG_DOWN | POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT,
            );
            let up = make_touch_contact(0, point, POINTER_FLAG_UP);
            let ok = unsafe {
                InjectTouchInput(1, &down) != 0 && {
                    thread::sleep(Duration::from_millis(20));
                    InjectTouchInput(1, &up) != 0
                }
            };
            if ok {
                return Ok(());
            }
        }
        self.mouse_click(point, MouseButton::Left)
    }

    fn touch_swipe(&self, from: PointF, to: PointF, duration_ms: u32) -> Result<()> {
        ensure_dpi_aware();
        let steps = (duration_ms / 16).clamp(4, 24);
        let delay = Duration::from_millis((u64::from(duration_ms) / u64::from(steps)).max(10));
        if ensure_touch_injection() {
            let down = make_touch_contact(
                0,
                from,
                POINTER_FLAG_DOWN | POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT,
            );
            if unsafe { InjectTouchInput(1, &down) } != 0 {
                for s in 1..=steps {
                    let t = f64::from(s) / f64::from(steps);
                    let pt = PointF::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
                    let mv = make_touch_contact(
                        0,
                        pt,
                        POINTER_FLAG_UPDATE | POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT,
                    );
                    thread::sleep(delay);
                    let _ = unsafe { InjectTouchInput(1, &mv) };
                }
                let up = make_touch_contact(0, to, POINTER_FLAG_UP);
                let _ = unsafe { InjectTouchInput(1, &up) };
                return Ok(());
            }
        }
        self.mouse_drag(from, to, MouseButton::Left, steps)
    }

    fn touch_pinch(
        &self,
        center: PointF,
        start_radius: f64,
        end_radius: f64,
        duration_ms: u32,
    ) -> Result<()> {
        ensure_dpi_aware();
        if !ensure_touch_injection() {
            return Err(AutomationError::unsupported(
                "Win32 InitializeTouchInjection unavailable in current session",
            ));
        }
        let steps = (duration_ms / 16).clamp(6, 24);
        let delay = Duration::from_millis((u64::from(duration_ms) / u64::from(steps)).max(10));
        let p1_0 = PointF::new(center.x - start_radius, center.y);
        let p2_0 = PointF::new(center.x + start_radius, center.y);
        let down = [
            make_touch_contact(
                0,
                p1_0,
                POINTER_FLAG_DOWN | POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT,
            ),
            make_touch_contact(
                1,
                p2_0,
                POINTER_FLAG_DOWN | POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT,
            ),
        ];
        if unsafe { InjectTouchInput(2, down.as_ptr()) } == 0 {
            return Err(AutomationError::transport("Win32 InjectTouchInput pinch down failed"));
        }
        for s in 1..=steps {
            let t = f64::from(s) / f64::from(steps);
            let r = start_radius + (end_radius - start_radius) * t;
            let mv = [
                make_touch_contact(
                    0,
                    PointF::new(center.x - r, center.y),
                    POINTER_FLAG_UPDATE | POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT,
                ),
                make_touch_contact(
                    1,
                    PointF::new(center.x + r, center.y),
                    POINTER_FLAG_UPDATE | POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT,
                ),
            ];
            thread::sleep(delay);
            let _ = unsafe { InjectTouchInput(2, mv.as_ptr()) };
        }
        let up = [
            make_touch_contact(0, PointF::new(center.x - end_radius, center.y), POINTER_FLAG_UP),
            make_touch_contact(1, PointF::new(center.x + end_radius, center.y), POINTER_FLAG_UP),
        ];
        let _ = unsafe { InjectTouchInput(2, up.as_ptr()) };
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
        ensure_dpi_aware();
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

    fn list_windows(&self) -> Result<Vec<OsWindowInfo>> {
        ensure_dpi_aware();
        struct ListCtx {
            fg: HWND,
            out: Vec<OsWindowInfo>,
        }
        unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let ctx = &mut *(lparam as *mut ListCtx);
            if IsWindowVisible(hwnd) == 0 {
                return 1;
            }
            let mut rc: RECT = zeroed();
            if GetWindowRect(hwnd, &mut rc) == 0 {
                return 1;
            }
            let w = rc.right - rc.left;
            let h = rc.bottom - rc.top;
            if w < 32 || h < 32 {
                return 1;
            }
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            ctx.out.push(OsWindowInfo {
                id: hwnd as usize as u64,
                pid,
                title: hwnd_text(hwnd),
                bounds: OsWindowRect {
                    x: f64::from(rc.left),
                    y: f64::from(rc.top),
                    width: f64::from(w),
                    height: f64::from(h),
                    input_scale: 1.0,
                },
                focused: hwnd == ctx.fg,
                minimized: IsIconic(hwnd) != 0,
            });
            1
        }
        let mut ctx = ListCtx {
            fg: unsafe { GetForegroundWindow() },
            out: Vec::new(),
        };
        unsafe {
            let _ = EnumWindows(Some(cb), &mut ctx as *mut ListCtx as LPARAM);
        }
        Ok(ctx.out)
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

    fn move_window_for_pid(&self, pid: u32, x: f64, y: f64) -> Result<()> {
        ensure_dpi_aware();
        let hwnd = find_hwnd_for_pid(pid).ok_or_else(|| {
            AutomationError::not_found(format!("no visible Win32 window for pid {pid}"))
        })?;
        unsafe {
            let ok = SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                x.round() as i32,
                y.round() as i32,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER,
            );
            if ok == 0 {
                return Err(AutomationError::transport("SetWindowPos(move) failed"));
            }
        }
        Ok(())
    }

    fn resize_window_for_pid(&self, pid: u32, width: f64, height: f64) -> Result<()> {
        ensure_dpi_aware();
        let hwnd = find_hwnd_for_pid(pid).ok_or_else(|| {
            AutomationError::not_found(format!("no visible Win32 window for pid {pid}"))
        })?;
        unsafe {
            let ok = SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                0,
                0,
                width.round() as i32,
                height.round() as i32,
                SWP_NOMOVE | SWP_NOZORDER,
            );
            if ok == 0 {
                return Err(AutomationError::transport("SetWindowPos(resize) failed"));
            }
        }
        Ok(())
    }

    fn minimize_window_for_pid(&self, pid: u32) -> Result<()> {
        let hwnd = find_hwnd_for_pid(pid).ok_or_else(|| {
            AutomationError::not_found(format!("no visible Win32 window for pid {pid}"))
        })?;
        unsafe {
            let _ = ShowWindow(hwnd, SW_MINIMIZE);
        }
        Ok(())
    }

    fn maximize_window_for_pid(&self, pid: u32) -> Result<()> {
        let hwnd = find_hwnd_for_pid(pid).ok_or_else(|| {
            AutomationError::not_found(format!("no visible Win32 window for pid {pid}"))
        })?;
        unsafe {
            let _ = ShowWindow(hwnd, SW_MAXIMIZE);
        }
        Ok(())
    }

    fn restore_window_for_pid(&self, pid: u32) -> Result<()> {
        let hwnd = find_hwnd_for_pid(pid).ok_or_else(|| {
            AutomationError::not_found(format!("no visible Win32 window for pid {pid}"))
        })?;
        unsafe {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        Ok(())
    }

    fn close_window_for_pid(&self, pid: u32) -> Result<()> {
        let hwnd = find_hwnd_for_pid(pid).ok_or_else(|| {
            AutomationError::not_found(format!("no visible Win32 window for pid {pid}"))
        })?;
        unsafe {
            let _ = PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
        Ok(())
    }

    fn get_clipboard(&self) -> Result<String> {
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return Err(AutomationError::transport("Win32 OpenClipboard failed"));
            }
            let handle = GetClipboardData(CF_UNICODETEXT);
            let text = if handle.is_null() {
                String::new()
            } else {
                let ptr = GlobalLock(handle) as *const u16;
                if ptr.is_null() {
                    String::new()
                } else {
                    let mut len = 0usize;
                    while *ptr.add(len) != 0 {
                        len += 1;
                    }
                    let slice = std::slice::from_raw_parts(ptr, len);
                    let s = String::from_utf16_lossy(slice);
                    GlobalUnlock(handle);
                    s
                }
            };
            CloseClipboard();
            Ok(text)
        }
    }

    fn set_clipboard(&self, text: &str) -> Result<()> {
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let bytes = wide.len() * size_of::<u16>();
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return Err(AutomationError::transport("Win32 OpenClipboard failed"));
            }
            EmptyClipboard();
            let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes);
            if hmem.is_null() {
                CloseClipboard();
                return Err(AutomationError::transport("Win32 GlobalAlloc failed"));
            }
            let ptr = GlobalLock(hmem) as *mut u16;
            if ptr.is_null() {
                GlobalFree(hmem);
                CloseClipboard();
                return Err(AutomationError::transport("Win32 GlobalLock failed"));
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
            GlobalUnlock(hmem);
            if SetClipboardData(CF_UNICODETEXT, hmem).is_null() {
                GlobalFree(hmem);
                CloseClipboard();
                return Err(AutomationError::transport("Win32 SetClipboardData failed"));
            }
            CloseClipboard();
        }
        Ok(())
    }

    fn click_native_dialog_button(&self, pid: u32, button_label: &str) -> Result<bool> {
        struct DialogSearch<'a> {
            target_pid: u32,
            label: &'a str,
            clicked: bool,
        }
        unsafe extern "system" fn child_cb(child: HWND, lparam: LPARAM) -> BOOL {
            let st = &mut *(lparam as *mut DialogSearch<'_>);
            let raw = hwnd_text(child);
            let clean = raw.replace('&', "");
            if clean.trim().eq_ignore_ascii_case(st.label) {
                let _ = SendMessageW(child, BM_CLICK, 0, 0);
                st.clicked = true;
                return 0;
            }
            1
        }
        unsafe extern "system" fn top_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let st = &mut *(lparam as *mut DialogSearch<'_>);
            if IsWindowVisible(hwnd) == 0 {
                return 1;
            }
            let mut wpid: u32 = 0;
            GetWindowThreadProcessId(hwnd, &mut wpid);
            if wpid == st.target_pid {
                let cls = hwnd_class(hwnd);
                if cls == "#32770" || cls.contains("Dialog") {
                    let _ = EnumChildWindows(hwnd, Some(child_cb), lparam);
                    if st.clicked {
                        return 0;
                    }
                }
            }
            1
        }
        let mut search = DialogSearch {
            target_pid: pid,
            label: button_label,
            clicked: false,
        };
        unsafe {
            let _ = EnumWindows(Some(top_cb), &mut search as *mut DialogSearch<'_> as LPARAM);
        }
        Ok(search.clicked)
    }

    fn native_accessibility_summary(&self, pid: u32) -> Result<String> {
        let mut out = String::new();
        for w in self.list_windows_for_pid(pid)? {
            let hwnd = w.id as usize as HWND;
            let cls = unsafe { hwnd_class(hwnd) };
            out.push_str(&format!(
                "HWND(0x{:x}) class=\"{}\" title=\"{}\" rect=({:.0},{:.0},{:.0}x{:.0})\n",
                w.id, cls, w.title, w.bounds.x, w.bounds.y, w.bounds.width, w.bounds.height
            ));
            unsafe extern "system" fn dump_child(child: HWND, lparam: LPARAM) -> BOOL {
                let buf = &mut *(lparam as *mut String);
                if buf.len() < 16_384 {
                    let c = hwnd_class(child);
                    let t = hwnd_text(child);
                    buf.push_str(&format!("  Child(0x{:x}) class=\"{}\" text=\"{}\"\n", child as usize, c, t));
                }
                1
            }
            unsafe {
                let _ = EnumChildWindows(hwnd, Some(dump_child), &mut out as *mut String as LPARAM);
            }
        }
        Ok(out)
    }
}

unsafe fn hwnd_text(hwnd: HWND) -> String {
    let mut buf = [0u16; 512];
    let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
    if len > 0 {
        String::from_utf16_lossy(&buf[..len as usize])
    } else {
        String::new()
    }
}

unsafe fn hwnd_class(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let len = GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
    if len > 0 {
        String::from_utf16_lossy(&buf[..len as usize])
    } else {
        String::new()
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

fn button_flags(button: MouseButton) -> (u32, u32, u32) {
    match button {
        MouseButton::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0),
        MouseButton::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0),
        MouseButton::XButton1 => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, XBUTTON1_DATA),
        MouseButton::XButton2 => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, XBUTTON2_DATA),
        MouseButton::Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0),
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
        "F1" => VK_F1,
        "F2" => VK_F2,
        "F3" => VK_F3,
        "F4" => VK_F4,
        "F5" => VK_F5,
        "F6" => VK_F6,
        "F7" => VK_F7,
        "F8" => VK_F8,
        "F9" => VK_F9,
        "F10" => VK_F10,
        "F11" => VK_F11,
        "F12" => VK_F12,
        "Shift" | "ShiftLeft" => VK_SHIFT,
        "Control" | "Ctrl" => VK_CONTROL,
        "Alt" | "Option" => VK_MENU,
        "Meta" | "Super" | "Win" => VK_LWIN,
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
        let dx = (((point.x - vx + 0.5) * 65536.0) / vw).floor() as i32;
        let dy = (((point.y - vy + 0.5) * 65536.0) / vh).floor() as i32;
        (dx.clamp(0, 65535), dy.clamp(0, 65535))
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
