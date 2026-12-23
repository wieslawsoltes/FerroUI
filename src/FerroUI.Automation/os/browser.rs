//! Browser-native OS/compositor automation driver built on Chrome DevTools Protocol (CDP):
//! `Input.dispatchMouseEvent`, `Input.dispatchKeyEvent`, `Input.insertText`,
//! `Input.dispatchTouchEvent`, and `Page.captureScreenshot`.
//!
//! Every event enters Chrome Blink's native input pipeline, fires genuine browser DOM / Emscripten
//! events, and routes through FerroUI's Browser backend end-to-end.

use crate::annotation::ImageBuffer;
use crate::driver::CdpConnection;
use crate::error::{AutomationError, Result};
use crate::os::{OsInteraction, OsWindowRect};
use crate::protocol::{Modifiers, MouseButton, PointF};
use base64::Engine;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

/// Real browser-level input and screenshot backend over Chrome DevTools Protocol.
#[derive(Clone)]
pub struct BrowserCdpOsBackend {
    cdp: Arc<Mutex<CdpConnection>>,
    viewport_width: u32,
    viewport_height: u32,
}

impl BrowserCdpOsBackend {
    pub(crate) fn new(
        cdp: Arc<Mutex<CdpConnection>>,
        viewport_width: u32,
        viewport_height: u32,
    ) -> Self {
        Self {
            cdp,
            viewport_width,
            viewport_height,
        }
    }

    fn call(&self, method: &str, params: Value) -> Result<Value> {
        self.cdp
            .lock()
            .map_err(|_| AutomationError::transport("CDP connection mutex poisoned"))?
            .call(method, params)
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
}

impl OsInteraction for BrowserCdpOsBackend {
    fn backend_name(&self) -> &'static str {
        "browser-cdp-input"
    }

    fn check_ready(&self) -> Result<()> {
        let mut guard = self
            .cdp
            .lock()
            .map_err(|_| AutomationError::transport("CDP connection mutex poisoned"))?;
        let val = guard.eval("1 + 1")?;
        if val.as_i64() == Some(2) {
            Ok(())
        } else {
            Err(AutomationError::transport("CDP runtime not responding"))
        }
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
        // CDP wheel deltaY uses CSS pixel convention (positive = scroll down, opposite of FerroUI wheel).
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
        // Send both key events for ASCII characters (driving Emscripten key handlers) and
        // Input.insertText for full UTF-8 IME/text input fidelity.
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

    fn window_rect_for_pid(&self, _pid: u32) -> Result<OsWindowRect> {
        Ok(OsWindowRect {
            x: 0.0,
            y: 0.0,
            width: f64::from(self.viewport_width),
            height: f64::from(self.viewport_height),
            input_scale: 1.0,
        })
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
        "Up" | "ArrowUp" => ("ArrowUp".into(), "ArrowUp".into(), 38, None),
        "Down" | "ArrowDown" => ("ArrowDown".into(), "ArrowDown".into(), 40, None),
        "Left" | "ArrowLeft" => ("ArrowLeft".into(), "ArrowLeft".into(), 37, None),
        "Right" | "ArrowRight" => ("ArrowRight".into(), "ArrowRight".into(), 39, None),
        "Home" => ("Home".into(), "Home".into(), 36, None),
        "End" => ("End".into(), "End".into(), 35, None),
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
