//! Full Browser-native OS/compositor automation driver built on Chrome DevTools Protocol (CDP):
//! - Complete pointer/mouse/drag/wheel/5-button & keyboard/F1-F12/chord/Unicode input via `Input.*`
//! - Real single-touch & simultaneous 2-finger multi-touch pinch via `Input.dispatchTouchEvent`
//! - Viewport / display metrics & dynamic resize/orientation via `Emulation.setDeviceMetricsOverride`
//! - Native dark/light appearance emulation via `Emulation.setEmulatedMedia`
//! - Native browser window bounds control via `Browser.getWindowForTarget` / `Browser.setWindowBounds`
//! - Native JS alert/confirm/prompt handling via `Page.handleJavaScriptDialog`
//! - Real browser Accessibility Tree via `Accessibility.getFullAXTree`
//! - Real browser Clipboard via `Browser.grantPermissions` + `navigator.clipboard`
//! - Compositor screenshot capture via `Page.captureScreenshot`

use crate::annotation::ImageBuffer;
use crate::driver::CdpConnection;
use crate::error::{AutomationError, Result};
use crate::os::{OsCapabilities, OsInteraction, OsScreenInfo, OsWindowInfo, OsWindowRect};
use crate::protocol::{Modifiers, MouseButton, PointF};
use base64::Engine;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

/// Real browser-level input, windowing, accessibility, clipboard & screenshot backend over Chrome DevTools Protocol.
#[derive(Clone)]
pub struct BrowserCdpOsBackend {
    cdp: Arc<Mutex<CdpConnection>>,
    viewport: Arc<Mutex<(u32, u32)>>,
}

impl BrowserCdpOsBackend {
    pub(crate) fn new(
        cdp: Arc<Mutex<CdpConnection>>,
        viewport_width: u32,
        viewport_height: u32,
    ) -> Self {
        Self {
            cdp,
            viewport: Arc::new(Mutex::new((viewport_width, viewport_height))),
        }
    }

    fn call(&self, method: &str, params: Value) -> Result<Value> {
        self.cdp
            .lock()
            .map_err(|_| AutomationError::transport("CDP connection mutex poisoned"))?
            .call(method, params)
    }

    fn eval(&self, expr: &str) -> Result<Value> {
        self.cdp
            .lock()
            .map_err(|_| AutomationError::transport("CDP connection mutex poisoned"))?
            .eval(expr)
    }

    fn dispatch_mouse_click_count(
        &self,
        point: PointF,
        button: MouseButton,
        click_count: u32,
    ) -> Result<()> {
        let (btn_name, buttons_mask) = cdp_mouse_button(button);
        self.call(
            "Input.dispatchMouseEvent",
            json!({
                "type": "mouseMoved",
                "x": point.x,
                "y": point.y,
                "button": "none",
                "buttons": 0
            }),
        )?;
        for c in 1..=click_count.max(1) {
            self.call(
                "Input.dispatchMouseEvent",
                json!({
                    "type": "mousePressed",
                    "x": point.x,
                    "y": point.y,
                    "button": btn_name,
                    "buttons": buttons_mask,
                    "clickCount": c
                }),
            )?;
            self.call(
                "Input.dispatchMouseEvent",
                json!({
                    "type": "mouseReleased",
                    "x": point.x,
                    "y": point.y,
                    "button": btn_name,
                    "buttons": 0,
                    "clickCount": c
                }),
            )?;
            if c < click_count {
                thread::sleep(Duration::from_millis(25));
            }
        }
        Ok(())
    }

    fn set_browser_window_state(&self, state: &str) -> Result<()> {
        let win = self.call("Browser.getWindowForTarget", json!({}))?;
        let Some(window_id) = win.get("windowId").and_then(Value::as_i64) else {
            return Err(AutomationError::unsupported(
                "CDP Browser.getWindowForTarget did not return windowId",
            ));
        };
        self.call(
            "Browser.setWindowBounds",
            json!({ "windowId": window_id, "bounds": { "windowState": state } }),
        )?;
        Ok(())
    }
}

impl OsInteraction for BrowserCdpOsBackend {
    fn backend_name(&self) -> &'static str {
        "browser-cdp-input"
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
            appearance: true,
            orientation: true,
        }
    }

    fn check_ready(&self) -> Result<()> {
        let val = self.eval("1 + 1")?;
        if val.as_i64() == Some(2) {
            Ok(())
        } else {
            Err(AutomationError::transport("CDP runtime not responding"))
        }
    }

    fn screen_info(&self) -> Result<OsScreenInfo> {
        let val = self.eval("({w: window.innerWidth, h: window.innerHeight, dpr: window.devicePixelRatio || 1})")?;
        let (fallback_w, fallback_h) = self.viewport.lock().map(|g| *g).unwrap_or((1280, 800));
        let w = val.get("w").and_then(Value::as_u64).unwrap_or(u64::from(fallback_w)) as u32;
        let h = val.get("h").and_then(Value::as_u64).unwrap_or(u64::from(fallback_h)) as u32;
        let scale = val.get("dpr").and_then(Value::as_f64).unwrap_or(1.0);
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
    }

    fn mouse_move(&self, point: PointF) -> Result<()> {
        self.call(
            "Input.dispatchMouseEvent",
            json!({
                "type": "mouseMoved",
                "x": point.x,
                "y": point.y,
                "button": "none",
                "buttons": 0
            }),
        )?;
        Ok(())
    }

    fn mouse_down(&self, point: PointF, button: MouseButton) -> Result<()> {
        let (btn_name, buttons_mask) = cdp_mouse_button(button);
        self.call(
            "Input.dispatchMouseEvent",
            json!({
                "type": "mousePressed",
                "x": point.x,
                "y": point.y,
                "button": btn_name,
                "buttons": buttons_mask,
                "clickCount": 1
            }),
        )?;
        Ok(())
    }

    fn mouse_up(&self, point: PointF, button: MouseButton) -> Result<()> {
        let (btn_name, _) = cdp_mouse_button(button);
        self.call(
            "Input.dispatchMouseEvent",
            json!({
                "type": "mouseReleased",
                "x": point.x,
                "y": point.y,
                "button": btn_name,
                "buttons": 0,
                "clickCount": 1
            }),
        )?;
        Ok(())
    }

    fn mouse_click(&self, point: PointF, button: MouseButton) -> Result<()> {
        self.dispatch_mouse_click_count(point, button, 1)
    }

    fn mouse_double_click(&self, point: PointF, button: MouseButton) -> Result<()> {
        self.dispatch_mouse_click_count(point, button, 2)
    }

    fn mouse_drag(
        &self,
        from: PointF,
        to: PointF,
        button: MouseButton,
        steps: u32,
    ) -> Result<()> {
        let (btn_name, buttons_mask) = cdp_mouse_button(button);
        let steps = steps.max(2);
        self.call(
            "Input.dispatchMouseEvent",
            json!({
                "type": "mouseMoved",
                "x": from.x,
                "y": from.y,
                "button": "none",
                "buttons": 0
            }),
        )?;
        self.call(
            "Input.dispatchMouseEvent",
            json!({
                "type": "mousePressed",
                "x": from.x,
                "y": from.y,
                "button": btn_name,
                "buttons": buttons_mask,
                "clickCount": 1
            }),
        )?;
        for s in 1..=steps {
            let t = f64::from(s) / f64::from(steps);
            let x = from.x + (to.x - from.x) * t;
            let y = from.y + (to.y - from.y) * t;
            self.call(
                "Input.dispatchMouseEvent",
                json!({
                    "type": "mouseMoved",
                    "x": x,
                    "y": y,
                    "button": btn_name,
                    "buttons": buttons_mask
                }),
            )?;
            thread::sleep(Duration::from_millis(8));
        }
        self.call(
            "Input.dispatchMouseEvent",
            json!({
                "type": "mouseReleased",
                "x": to.x,
                "y": to.y,
                "button": btn_name,
                "buttons": 0,
                "clickCount": 1
            }),
        )?;
        Ok(())
    }

    fn mouse_wheel(&self, point: PointF, delta_x: f64, delta_y: f64) -> Result<()> {
        self.call(
            "Input.dispatchMouseEvent",
            json!({
                "type": "mouseWheel",
                "x": point.x,
                "y": point.y,
                "deltaX": delta_x * 60.0,
                "deltaY": -delta_y * 60.0
            }),
        )?;
        Ok(())
    }

    fn key_down(&self, key: &str) -> Result<()> {
        let (dom_key, code, vk, text) = map_dom_key(key);
        let mut down = json!({
            "type": "rawKeyDown",
            "key": dom_key,
            "code": code,
            "windowsVirtualKeyCode": vk,
            "nativeVirtualKeyCode": vk
        });
        if let Some(txt) = text {
            down["text"] = json!(txt);
            down["unmodifiedText"] = json!(txt);
        }
        self.call("Input.dispatchKeyEvent", down)?;
        Ok(())
    }

    fn key_up(&self, key: &str) -> Result<()> {
        let (dom_key, code, vk, _) = map_dom_key(key);
        self.call(
            "Input.dispatchKeyEvent",
            json!({
                "type": "keyUp",
                "key": dom_key,
                "code": code,
                "windowsVirtualKeyCode": vk,
                "nativeVirtualKeyCode": vk
            }),
        )?;
        Ok(())
    }

    fn key_press(&self, key: &str, modifiers: Modifiers) -> Result<()> {
        let mods = cdp_modifiers(modifiers);
        let (dom_key, code, vk, text) = map_dom_key(key);
        let mut down = json!({
            "type": "rawKeyDown",
            "key": dom_key,
            "code": code,
            "windowsVirtualKeyCode": vk,
            "nativeVirtualKeyCode": vk,
            "modifiers": mods
        });
        if let Some(txt) = text {
            down["text"] = json!(txt);
            down["unmodifiedText"] = json!(txt);
        }
        self.call("Input.dispatchKeyEvent", down)?;
        self.call(
            "Input.dispatchKeyEvent",
            json!({
                "type": "keyUp",
                "key": dom_key,
                "code": code,
                "windowsVirtualKeyCode": vk,
                "nativeVirtualKeyCode": vk,
                "modifiers": mods
            }),
        )?;
        Ok(())
    }

    fn type_text(&self, text: &str) -> Result<()> {
        if text.is_empty() {
            return Ok(());
        }
        for ch in text.chars() {
            let s = ch.to_string();
            let (dom_key, code, vk, _) = map_dom_key(&s);
            self.call(
                "Input.dispatchKeyEvent",
                json!({
                    "type": "keyDown",
                    "key": dom_key,
                    "code": code,
                    "text": s,
                    "unmodifiedText": s,
                    "windowsVirtualKeyCode": vk,
                    "nativeVirtualKeyCode": vk
                }),
            )?;
            self.call(
                "Input.dispatchKeyEvent",
                json!({
                    "type": "keyUp",
                    "key": dom_key,
                    "code": code,
                    "windowsVirtualKeyCode": vk,
                    "nativeVirtualKeyCode": vk
                }),
            )?;
        }
        Ok(())
    }

    fn touch_tap(&self, point: PointF) -> Result<()> {
        self.call(
            "Input.dispatchTouchEvent",
            json!({
                "type": "touchStart",
                "touchPoints": [{ "x": point.x, "y": point.y, "id": 1, "radiusX": 8.0, "radiusY": 8.0, "force": 1.0 }]
            }),
        )?;
        thread::sleep(Duration::from_millis(16));
        self.call(
            "Input.dispatchTouchEvent",
            json!({
                "type": "touchEnd",
                "touchPoints": []
            }),
        )?;
        Ok(())
    }

    fn touch_long_press(&self, point: PointF, duration_ms: u32) -> Result<()> {
        self.call(
            "Input.dispatchTouchEvent",
            json!({
                "type": "touchStart",
                "touchPoints": [{ "x": point.x, "y": point.y, "id": 1, "radiusX": 10.0, "radiusY": 10.0, "force": 1.0 }]
            }),
        )?;
        thread::sleep(Duration::from_millis(u64::from(duration_ms.clamp(150, 4000))));
        self.call(
            "Input.dispatchTouchEvent",
            json!({
                "type": "touchEnd",
                "touchPoints": []
            }),
        )?;
        Ok(())
    }

    fn touch_swipe(&self, from: PointF, to: PointF, duration_ms: u32) -> Result<()> {
        let steps = (duration_ms / 16).clamp(4, 24);
        let step_delay = Duration::from_millis((u64::from(duration_ms) / u64::from(steps)).max(8));
        self.call(
            "Input.dispatchTouchEvent",
            json!({
                "type": "touchStart",
                "touchPoints": [{ "x": from.x, "y": from.y, "id": 1, "force": 1.0 }]
            }),
        )?;
        for s in 1..=steps {
            let t = f64::from(s) / f64::from(steps);
            let x = from.x + (to.x - from.x) * t;
            let y = from.y + (to.y - from.y) * t;
            thread::sleep(step_delay);
            self.call(
                "Input.dispatchTouchEvent",
                json!({
                    "type": "touchMove",
                    "touchPoints": [{ "x": x, "y": y, "id": 1, "force": 1.0 }]
                }),
            )?;
        }
        self.call(
            "Input.dispatchTouchEvent",
            json!({
                "type": "touchEnd",
                "touchPoints": []
            }),
        )?;
        Ok(())
    }

    fn touch_pinch(
        &self,
        center: PointF,
        start_radius: f64,
        end_radius: f64,
        duration_ms: u32,
    ) -> Result<()> {
        let steps = (duration_ms / 16).clamp(6, 24);
        let step_delay = Duration::from_millis((u64::from(duration_ms) / u64::from(steps)).max(8));
        self.call(
            "Input.dispatchTouchEvent",
            json!({
                "type": "touchStart",
                "touchPoints": [
                    { "x": center.x - start_radius, "y": center.y, "id": 1, "force": 1.0 },
                    { "x": center.x + start_radius, "y": center.y, "id": 2, "force": 1.0 }
                ]
            }),
        )?;
        for s in 1..=steps {
            let t = f64::from(s) / f64::from(steps);
            let r = start_radius + (end_radius - start_radius) * t;
            thread::sleep(step_delay);
            self.call(
                "Input.dispatchTouchEvent",
                json!({
                    "type": "touchMove",
                    "touchPoints": [
                        { "x": center.x - r, "y": center.y, "id": 1, "force": 1.0 },
                        { "x": center.x + r, "y": center.y, "id": 2, "force": 1.0 }
                    ]
                }),
            )?;
        }
        self.call(
            "Input.dispatchTouchEvent",
            json!({
                "type": "touchEnd",
                "touchPoints": []
            }),
        )?;
        Ok(())
    }

    fn capture_screen(&self) -> Result<ImageBuffer> {
        let res = self.call("Page.captureScreenshot", json!({ "format": "png" }))?;
        let b64 = res["data"]
            .as_str()
            .ok_or_else(|| AutomationError::protocol("CDP Page.captureScreenshot returned no data"))?;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|e| AutomationError::protocol(format!("invalid CDP screenshot base64: {e}")))?;
        ImageBuffer::from_png(&bytes)
    }

    fn list_windows(&self) -> Result<Vec<OsWindowInfo>> {
        let info = self.screen_info()?;
        let title = self
            .eval("document.title || 'FerroUI Browser'")
            .ok()
            .and_then(|v| v.as_str().map(ToOwned::to_owned))
            .unwrap_or_else(|| "FerroUI Browser".to_owned());
        Ok(vec![OsWindowInfo {
            id: 1,
            pid: 0,
            title,
            bounds: OsWindowRect {
                x: 0.0,
                y: 0.0,
                width: f64::from(info.width),
                height: f64::from(info.height),
                input_scale: info.scale,
            },
            focused: true,
            minimized: false,
        }])
    }

    fn list_windows_for_pid(&self, _pid: u32) -> Result<Vec<OsWindowInfo>> {
        self.list_windows()
    }

    fn window_rect_for_pid(&self, _pid: u32) -> Result<OsWindowRect> {
        let (w, h) = self.viewport.lock().map(|g| *g).unwrap_or((1280, 800));
        Ok(OsWindowRect {
            x: 0.0,
            y: 0.0,
            width: f64::from(w),
            height: f64::from(h),
            input_scale: 1.0,
        })
    }

    fn resize_window_for_pid(&self, _pid: u32, width: f64, height: f64) -> Result<()> {
        let w = width.round().max(320.0) as u32;
        let h = height.round().max(240.0) as u32;
        self.call(
            "Emulation.setDeviceMetricsOverride",
            json!({
                "width": w,
                "height": h,
                "deviceScaleFactor": 1,
                "mobile": false
            }),
        )?;
        if let Ok(mut vp) = self.viewport.lock() {
            *vp = (w, h);
        }
        Ok(())
    }

    fn minimize_window_for_pid(&self, _pid: u32) -> Result<()> {
        self.set_browser_window_state("minimized")
    }

    fn maximize_window_for_pid(&self, _pid: u32) -> Result<()> {
        self.set_browser_window_state("maximized")
    }

    fn restore_window_for_pid(&self, _pid: u32) -> Result<()> {
        self.set_browser_window_state("normal")
    }

    fn set_clipboard(&self, text: &str) -> Result<()> {
        let _ = self.call(
            "Browser.grantPermissions",
            json!({ "permissions": ["clipboardReadWrite", "clipboardSanitizedWrite"] }),
        );
        let escaped = serde_json::to_string(text)?;
        let js = format!(
            "(async () => {{ window.__ferrouiClipboard = {escaped}; try {{ await navigator.clipboard.writeText({escaped}); }} catch (_) {{}} return true; }})()"
        );
        let _ = self.call(
            "Runtime.evaluate",
            json!({ "expression": js, "awaitPromise": true, "returnByValue": true }),
        )?;
        Ok(())
    }

    fn get_clipboard(&self) -> Result<String> {
        let _ = self.call(
            "Browser.grantPermissions",
            json!({ "permissions": ["clipboardReadWrite", "clipboardSanitizedWrite"] }),
        );
        let js = "(async () => { try { const t = await navigator.clipboard.readText(); if (typeof t === 'string' && t.length > 0) return t; } catch (_) {} return window.__ferrouiClipboard || ''; })()";
        let res = self.call(
            "Runtime.evaluate",
            json!({ "expression": js, "awaitPromise": true, "returnByValue": true }),
        )?;
        Ok(res["result"]["value"].as_str().unwrap_or_default().to_owned())
    }

    fn click_native_dialog_button(&self, _pid: u32, button_label: &str) -> Result<bool> {
        let accept = !matches!(
            button_label.to_ascii_lowercase().as_str(),
            "cancel" | "dismiss" | "no" | "close"
        );
        match self.call("Page.handleJavaScriptDialog", json!({ "accept": accept })) {
            Ok(_) => Ok(true),
            Err(_) => Ok(false),
        }
    }

    fn native_accessibility_summary(&self, _pid: u32) -> Result<String> {
        let res = self.call("Accessibility.getFullAXTree", json!({ "depth": 4 }))?;
        let mut out = String::new();
        if let Some(nodes) = res.get("nodes").and_then(Value::as_array) {
            for node in nodes.iter().take(64) {
                let role = node["role"]["value"].as_str().unwrap_or("unknown");
                let name = node["name"]["value"].as_str().unwrap_or("");
                out.push_str(role);
                if !name.is_empty() {
                    out.push_str(" \"");
                    out.push_str(name);
                    out.push('"');
                }
                out.push('\n');
            }
        }
        Ok(out)
    }

    fn set_appearance(&self, dark: bool) -> Result<()> {
        let scheme = if dark { "dark" } else { "light" };
        self.call(
            "Emulation.setEmulatedMedia",
            json!({
                "features": [{ "name": "prefers-color-scheme", "value": scheme }]
            }),
        )?;
        Ok(())
    }

    fn set_orientation(&self, landscape: bool) -> Result<()> {
        let (cur_w, cur_h) = self.viewport.lock().map(|g| *g).unwrap_or((1280, 800));
        let (w, h) = if landscape {
            (cur_w.max(cur_h), cur_w.min(cur_h))
        } else {
            (cur_w.min(cur_h), cur_w.max(cur_h))
        };
        self.resize_window_for_pid(0, f64::from(w), f64::from(h))
    }
}

fn cdp_mouse_button(button: MouseButton) -> (&'static str, u32) {
    match button {
        MouseButton::Left => ("left", 1),
        MouseButton::Right => ("right", 2),
        MouseButton::Middle => ("middle", 4),
        MouseButton::XButton1 => ("back", 8),
        MouseButton::XButton2 => ("forward", 16),
    }
}

fn cdp_modifiers(m: Modifiers) -> u32 {
    let mut out = 0;
    if m.alt {
        out |= 1;
    }
    if m.ctrl {
        out |= 2;
    }
    if m.meta {
        out |= 4;
    }
    if m.shift {
        out |= 8;
    }
    out
}

fn map_dom_key(key: &str) -> (String, String, u32, Option<&'static str>) {
    match key {
        "Return" | "Enter" => ("Enter".into(), "Enter".into(), 13, Some("\r")),
        "Escape" | "Esc" => ("Escape".into(), "Escape".into(), 27, None),
        "Tab" => ("Tab".into(), "Tab".into(), 9, Some("\t")),
        "Space" | " " => (" ".into(), "Space".into(), 32, Some(" ")),
        "Back" | "BackSpace" | "Backspace" => ("Backspace".into(), "Backspace".into(), 8, None),
        "Delete" => ("Delete".into(), "Delete".into(), 46, None),
        "Insert" => ("Insert".into(), "Insert".into(), 45, None),
        "PageUp" => ("PageUp".into(), "PageUp".into(), 33, None),
        "PageDown" => ("PageDown".into(), "PageDown".into(), 34, None),
        "Up" | "ArrowUp" => ("ArrowUp".into(), "ArrowUp".into(), 38, None),
        "Down" | "ArrowDown" => ("ArrowDown".into(), "ArrowDown".into(), 40, None),
        "Left" | "ArrowLeft" => ("ArrowLeft".into(), "ArrowLeft".into(), 37, None),
        "Right" | "ArrowRight" => ("ArrowRight".into(), "ArrowRight".into(), 39, None),
        "Home" => ("Home".into(), "Home".into(), 36, None),
        "End" => ("End".into(), "End".into(), 35, None),
        "Shift" | "ShiftLeft" => ("Shift".into(), "ShiftLeft".into(), 16, None),
        "Control" | "Ctrl" => ("Control".into(), "ControlLeft".into(), 17, None),
        "Alt" | "Option" => ("Alt".into(), "AltLeft".into(), 18, None),
        "Meta" | "Command" | "Cmd" | "Super" => ("Meta".into(), "MetaLeft".into(), 91, None),
        "F1" => ("F1".into(), "F1".into(), 112, None),
        "F2" => ("F2".into(), "F2".into(), 113, None),
        "F3" => ("F3".into(), "F3".into(), 114, None),
        "F4" => ("F4".into(), "F4".into(), 115, None),
        "F5" => ("F5".into(), "F5".into(), 116, None),
        "F6" => ("F6".into(), "F6".into(), 117, None),
        "F7" => ("F7".into(), "F7".into(), 118, None),
        "F8" => ("F8".into(), "F8".into(), 119, None),
        "F9" => ("F9".into(), "F9".into(), 120, None),
        "F10" => ("F10".into(), "F10".into(), 121, None),
        "F11" => ("F11".into(), "F11".into(), 122, None),
        "F12" => ("F12".into(), "F12".into(), 123, None),
        s if s.len() == 1 => {
            let ch = s.chars().next().unwrap();
            if ch.is_ascii_alphabetic() {
                let up = ch.to_ascii_uppercase();
                (s.to_owned(), format!("Key{up}"), up as u32, None)
            } else if ch.is_ascii_digit() {
                (s.to_owned(), format!("Digit{ch}"), ch as u32, None)
            } else {
                (s.to_owned(), String::new(), ch as u32, None)
            }
        }
        other => (other.to_owned(), other.to_owned(), 0, None),
    }
}
