//! 100% Appium 2/3 & W3C WebDriver compatible Rust client (`AppiumDriver` and `WebElement`).
//!
//! Works transparently over BOTH:
//! - Standard HTTP/1.1 W3C WebDriver / Appium servers (`AppiumDriver::connect("http://127.0.0.1:4723", caps)` —
//!   compatible with our built-in [`crate::appium::AppiumServer`], Appium 2/3, XCUITest, UiAutomator2,
//!   WinAppDriver, Mac2Driver, and Selenium Grid), AND
//! - Direct zero-hop FerroUI sessions (`AppiumDriver::from_driver(driver, caps)`), sharing 100%
//!   identical W3C WebDriver & Appium protocol semantics.

use crate::annotation::ImageBuffer;
use crate::appium::actions::{ActionChains, ActionSequence};
use crate::appium::server::{HttpResponse, LocalAppiumDispatcher};
use crate::appium::{
    By, Capabilities, Cookie, LogEntry, Orientation, Rect, ScreenRecordingOptions, SessionStatus,
    Timeouts, LEGACY_ELEMENT_KEY, W3C_ELEMENT_KEY,
};
use crate::driver::AutomationDriver;
use crate::error::{AutomationError, Result};
use base64::Engine;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

#[derive(Clone)]
enum Transport {
    Http {
        host_port: String,
        base_path: String,
    },
    Direct(Rc<LocalAppiumDispatcher>),
}

impl Transport {
    fn request(&self, method: &str, path: &str, body: Value) -> Result<Value> {
        let resp = match self {
            Self::Direct(disp) => disp.dispatch(method, path, body),
            Self::Http {
                host_port,
                base_path,
            } => http_json_request(host_port, base_path, method, path, body)?,
        };
        if resp.status >= 400 {
            let err_obj = resp.body.get("value").unwrap_or(&resp.body);
            let err_code = err_obj
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("unknown error");
            let msg = err_obj
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("WebDriver request failed");
            return Err(match err_code {
                "no such element" | "no such window" | "no such alert" | "no such cookie"
                | "no such frame" | "no such shadow root" => {
                    AutomationError::not_found(format!("{err_code}: {msg}"))
                }
                "invalid argument" | "invalid selector" => {
                    AutomationError::invalid_input(format!("{err_code}: {msg}"))
                }
                "timeout" | "script timeout" => {
                    AutomationError::timeout(format!("{err_code}: {msg}"))
                }
                "unsupported operation" => {
                    AutomationError::unsupported(format!("{err_code}: {msg}"))
                }
                _ => AutomationError::protocol(format!("{err_code}: {msg}")),
            });
        }
        Ok(resp.body.get("value").cloned().unwrap_or(Value::Null))
    }
}

/// 100% Appium 2/3 & W3C WebDriver compatible client session.
pub struct AppiumDriver {
    transport: Transport,
    session_id: String,
    capabilities: Value,
    quit_on_drop: bool,
}

impl AppiumDriver {
    /// Connects to any W3C WebDriver / Appium 2/3 HTTP server (e.g., `"http://127.0.0.1:4723"`)
    /// and creates a new session with `capabilities`.
    pub fn connect(server_url: &str, capabilities: Capabilities) -> Result<Self> {
        let (host_port, base_path) = parse_http_url(server_url)?;
        let transport = Transport::Http {
            host_port,
            base_path,
        };
        let val = transport.request(
            "POST",
            "/session",
            capabilities.to_w3c_new_session_body(),
        )?;
        let session_id = val
            .get("sessionId")
            .and_then(Value::as_str)
            .ok_or_else(|| AutomationError::protocol("W3C POST /session missing `sessionId`"))?
            .to_owned();
        let caps = val.get("capabilities").cloned().unwrap_or(Value::Null);
        Ok(Self {
            transport,
            session_id,
            capabilities: caps,
            quit_on_drop: true,
        })
    }

    /// Attaches to an existing session ID on a running W3C WebDriver / Appium HTTP server.
    pub fn attach_http(server_url: &str, session_id: impl Into<String>) -> Result<Self> {
        let (host_port, base_path) = parse_http_url(server_url)?;
        let transport = Transport::Http {
            host_port,
            base_path,
        };
        let session_id = session_id.into();
        let caps = transport.request("GET", &format!("/session/{session_id}"), Value::Null)?;
        Ok(Self {
            transport,
            session_id,
            capabilities: caps,
            quit_on_drop: false,
        })
    }

    /// Wraps any FerroUI [`AutomationDriver`] directly with the full W3C WebDriver & Appium API
    /// (zero extra network hops, 100% identical semantics to [`Self::connect`]).
    pub fn from_driver<D: AutomationDriver + 'static>(
        driver: D,
        capabilities: Capabilities,
    ) -> Result<Self> {
        Self::from_boxed_driver(Box::new(driver), capabilities)
    }

    /// Wraps an already-boxed [`AutomationDriver`] directly with the full W3C WebDriver & Appium API.
    pub fn from_boxed_driver(
        driver: Box<dyn AutomationDriver>,
        capabilities: Capabilities,
    ) -> Result<Self> {
        let dispatcher = Rc::new(LocalAppiumDispatcher::new());
        let session_id = dispatcher.attach_driver(driver, capabilities);
        let transport = Transport::Direct(dispatcher);
        let caps = transport.request("GET", &format!("/session/{session_id}"), Value::Null)?;
        Ok(Self {
            transport,
            session_id,
            capabilities: caps,
            quit_on_drop: true,
        })
    }

    /// Queries server readiness (`GET /status`).
    pub fn status(&self) -> Result<SessionStatus> {
        let val = self.transport.request("GET", "/status", Value::Null)?;
        Ok(SessionStatus {
            ready: val.get("ready").and_then(Value::as_bool).unwrap_or(false),
            message: val
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
        })
    }

    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    pub fn capabilities(&self) -> &Value {
        &self.capabilities
    }

    fn spath(&self, suffix: &str) -> String {
        if suffix.is_empty() {
            format!("/session/{}", self.session_id)
        } else {
            format!("/session/{}/{}", self.session_id, suffix.trim_start_matches('/'))
        }
    }

    /// Closes and deletes the WebDriver/Appium session (`DELETE /session/:id`).
    pub fn quit(mut self) -> Result<()> {
        self.quit_on_drop = false;
        let _ = self.transport.request("DELETE", &self.spath(""), Value::Null)?;
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Timeouts
    // -------------------------------------------------------------------------

    pub fn get_timeouts(&self) -> Result<Timeouts> {
        let val = self
            .transport
            .request("GET", &self.spath("timeouts"), Value::Null)?;
        Ok(serde_json::from_value(val)?)
    }

    pub fn set_timeouts(&self, timeouts: Timeouts) -> Result<()> {
        let _ = self.transport.request(
            "POST",
            &self.spath("timeouts"),
            serde_json::to_value(timeouts)?,
        )?;
        Ok(())
    }

    pub fn implicitly_wait(&self, duration: Duration) -> Result<()> {
        let _ = self.transport.request(
            "POST",
            &self.spath("timeouts"),
            json!({ "implicit": duration.as_millis() as u64 }),
        )?;
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Navigation & Page Source
    // -------------------------------------------------------------------------

    pub fn title(&self) -> Result<String> {
        let val = self.transport.request("GET", &self.spath("title"), Value::Null)?;
        Ok(val.as_str().unwrap_or_default().to_owned())
    }

    pub fn current_url(&self) -> Result<String> {
        let val = self.transport.request("GET", &self.spath("url"), Value::Null)?;
        Ok(val.as_str().unwrap_or_default().to_owned())
    }

    pub fn get(&self, url: &str) -> Result<()> {
        let _ = self
            .transport
            .request("POST", &self.spath("url"), json!({ "url": url }))?;
        Ok(())
    }

    pub fn back(&self) -> Result<()> {
        let _ = self.transport.request("POST", &self.spath("back"), json!({}))?;
        Ok(())
    }

    pub fn forward(&self) -> Result<()> {
        let _ = self
            .transport
            .request("POST", &self.spath("forward"), json!({}))?;
        Ok(())
    }

    pub fn refresh(&self) -> Result<()> {
        let _ = self
            .transport
            .request("POST", &self.spath("refresh"), json!({}))?;
        Ok(())
    }

    /// Returns the live Appium XML UI hierarchy (`GET /session/:id/source`).
    pub fn page_source(&self) -> Result<String> {
        let val = self
            .transport
            .request("GET", &self.spath("source"), Value::Null)?;
        Ok(val.as_str().unwrap_or_default().to_owned())
    }

    // -------------------------------------------------------------------------
    // Element Discovery
    // -------------------------------------------------------------------------

    pub fn find_element(&self, by: By) -> Result<WebElement> {
        let (using, value) = by.to_wire();
        let val = self.transport.request(
            "POST",
            &self.spath("element"),
            json!({ "using": using, "value": value }),
        )?;
        let eid = extract_element_id(&val)?;
        Ok(WebElement {
            transport: self.transport.clone(),
            session_id: self.session_id.clone(),
            element_id: eid,
        })
    }

    pub fn find_elements(&self, by: By) -> Result<Vec<WebElement>> {
        let (using, value) = by.to_wire();
        let val = self.transport.request(
            "POST",
            &self.spath("elements"),
            json!({ "using": using, "value": value }),
        )?;
        let mut out = Vec::new();
        if let Some(arr) = val.as_array() {
            for item in arr {
                if let Ok(eid) = extract_element_id(item) {
                    out.push(WebElement {
                        transport: self.transport.clone(),
                        session_id: self.session_id.clone(),
                        element_id: eid,
                    });
                }
            }
        }
        Ok(out)
    }

    pub fn active_element(&self) -> Result<WebElement> {
        let val = self
            .transport
            .request("GET", &self.spath("element/active"), Value::Null)?;
        let eid = extract_element_id(&val)?;
        Ok(WebElement {
            transport: self.transport.clone(),
            session_id: self.session_id.clone(),
            element_id: eid,
        })
    }

    // -------------------------------------------------------------------------
    // Window, Context, Orientation & Settings
    // -------------------------------------------------------------------------

    pub fn window_handle(&self) -> Result<String> {
        let val = self
            .transport
            .request("GET", &self.spath("window"), Value::Null)?;
        Ok(val.as_str().unwrap_or_default().to_owned())
    }

    pub fn window_handles(&self) -> Result<Vec<String>> {
        let val = self
            .transport
            .request("GET", &self.spath("window/handles"), Value::Null)?;
        Ok(val
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(ToOwned::to_owned)
                    .collect()
            })
            .unwrap_or_default())
    }

    pub fn switch_to_window(&self, handle: &str) -> Result<()> {
        let _ = self.transport.request(
            "POST",
            &self.spath("window"),
            json!({ "handle": handle }),
        )?;
        Ok(())
    }

    pub fn close_window(&self) -> Result<Vec<String>> {
        let val = self
            .transport
            .request("DELETE", &self.spath("window"), Value::Null)?;
        Ok(val
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(ToOwned::to_owned)
                    .collect()
            })
            .unwrap_or_default())
    }

    pub fn new_window(&self, window_type: &str) -> Result<String> {
        let val = self.transport.request(
            "POST",
            &self.spath("window/new"),
            json!({ "type": window_type }),
        )?;
        Ok(val
            .get("handle")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned())
    }

    pub fn window_rect(&self) -> Result<Rect> {
        let val = self
            .transport
            .request("GET", &self.spath("window/rect"), Value::Null)?;
        Ok(serde_json::from_value(val)?)
    }

    pub fn set_window_rect(&self, width: f64, height: f64) -> Result<Rect> {
        let val = self.transport.request(
            "POST",
            &self.spath("window/rect"),
            json!({ "width": width, "height": height }),
        )?;
        Ok(serde_json::from_value(val)?)
    }

    pub fn maximize_window(&self) -> Result<Rect> {
        let val = self
            .transport
            .request("POST", &self.spath("window/maximize"), json!({}))?;
        Ok(serde_json::from_value(val)?)
    }

    pub fn minimize_window(&self) -> Result<Rect> {
        let val = self
            .transport
            .request("POST", &self.spath("window/minimize"), json!({}))?;
        Ok(serde_json::from_value(val)?)
    }

    pub fn fullscreen_window(&self) -> Result<Rect> {
        let val = self
            .transport
            .request("POST", &self.spath("window/fullscreen"), json!({}))?;
        Ok(serde_json::from_value(val)?)
    }

    pub fn context(&self) -> Result<String> {
        let val = self
            .transport
            .request("GET", &self.spath("context"), Value::Null)?;
        Ok(val.as_str().unwrap_or_default().to_owned())
    }

    pub fn contexts(&self) -> Result<Vec<String>> {
        let val = self
            .transport
            .request("GET", &self.spath("contexts"), Value::Null)?;
        Ok(val
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(ToOwned::to_owned)
                    .collect()
            })
            .unwrap_or_default())
    }

    pub fn switch_to_context(&self, name: &str) -> Result<()> {
        let _ = self
            .transport
            .request("POST", &self.spath("context"), json!({ "name": name }))?;
        Ok(())
    }

    pub fn orientation(&self) -> Result<Orientation> {
        let val = self
            .transport
            .request("GET", &self.spath("orientation"), Value::Null)?;
        Ok(serde_json::from_value(val)?)
    }

    pub fn set_orientation(&self, orientation: Orientation) -> Result<()> {
        let _ = self.transport.request(
            "POST",
            &self.spath("orientation"),
            json!({ "orientation": orientation }),
        )?;
        Ok(())
    }

    pub fn settings(&self) -> Result<Value> {
        self.transport
            .request("GET", &self.spath("appium/settings"), Value::Null)
    }

    pub fn update_settings(&self, settings: Value) -> Result<()> {
        let _ = self.transport.request(
            "POST",
            &self.spath("appium/settings"),
            json!({ "settings": settings }),
        )?;
        Ok(())
    }

    // -------------------------------------------------------------------------
    // W3C Actions, Screenshots, Video Recording, Clipboard, Alerts, Scripts, Logs
    // -------------------------------------------------------------------------

    pub fn perform_actions(&self, actions: Vec<ActionSequence>) -> Result<()> {
        let _ = self.transport.request(
            "POST",
            &self.spath("actions"),
            json!({ "actions": actions }),
        )?;
        Ok(())
    }

    pub fn perform_action_chains(&self, chains: ActionChains) -> Result<()> {
        self.perform_actions(chains.build())
    }

    pub fn release_actions(&self) -> Result<()> {
        let _ = self
            .transport
            .request("DELETE", &self.spath("actions"), Value::Null)?;
        Ok(())
    }

    pub fn screenshot_base64(&self) -> Result<String> {
        let val = self
            .transport
            .request("GET", &self.spath("screenshot"), Value::Null)?;
        Ok(val.as_str().unwrap_or_default().to_owned())
    }

    pub fn screenshot_png(&self) -> Result<Vec<u8>> {
        let b64 = self.screenshot_base64()?;
        base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|e| AutomationError::protocol(format!("invalid screenshot base64: {e}")))
    }

    pub fn screenshot_image(&self) -> Result<ImageBuffer> {
        let png = self.screenshot_png()?;
        ImageBuffer::from_png(&png)
    }

    pub fn save_screenshot(&self, path: impl AsRef<Path>) -> Result<()> {
        let png = self.screenshot_png()?;
        if let Some(parent) = path.as_ref().parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, png)?;
        Ok(())
    }

    pub fn start_recording_screen(&self, options: ScreenRecordingOptions) -> Result<()> {
        let _ = self.transport.request(
            "POST",
            &self.spath("appium/start_recording_screen"),
            json!({ "options": options }),
        )?;
        Ok(())
    }

    pub fn stop_recording_screen(&self) -> Result<Vec<u8>> {
        let val = self.transport.request(
            "POST",
            &self.spath("appium/stop_recording_screen"),
            json!({}),
        )?;
        let b64 = val.as_str().unwrap_or_default();
        base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|e| AutomationError::protocol(format!("invalid video base64: {e}")))
    }

    pub fn set_clipboard(&self, text: &str) -> Result<()> {
        let b64 = base64::engine::general_purpose::STANDARD.encode(text.as_bytes());
        let _ = self.transport.request(
            "POST",
            &self.spath("appium/device/set_clipboard"),
            json!({ "content": b64, "contentType": "plaintext" }),
        )?;
        Ok(())
    }

    pub fn get_clipboard(&self) -> Result<String> {
        let val = self.transport.request(
            "POST",
            &self.spath("appium/device/get_clipboard"),
            json!({ "contentType": "plaintext" }),
        )?;
        let b64 = val.as_str().unwrap_or_default();
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|e| AutomationError::protocol(format!("invalid clipboard base64: {e}")))?;
        Ok(String::from_utf8_lossy(&bytes).to_string())
    }

    pub fn press_keycode(&self, keycode: u32) -> Result<()> {
        let _ = self.transport.request(
            "POST",
            &self.spath("appium/device/press_keycode"),
            json!({ "keycode": keycode }),
        )?;
        Ok(())
    }

    pub fn long_press_keycode(&self, keycode: u32) -> Result<()> {
        let _ = self.transport.request(
            "POST",
            &self.spath("appium/device/long_press_keycode"),
            json!({ "keycode": keycode }),
        )?;
        Ok(())
    }

    pub fn system_time(&self) -> Result<String> {
        let val = self.transport.request(
            "GET",
            &self.spath("appium/device/system_time"),
            Value::Null,
        )?;
        Ok(val.as_str().unwrap_or_default().to_owned())
    }

    pub fn app_state(&self, app_id: &str) -> Result<u32> {
        let val = self.transport.request(
            "POST",
            &self.spath("appium/device/app_state"),
            json!({ "appId": app_id }),
        )?;
        Ok(val.as_u64().unwrap_or(0) as u32)
    }

    pub fn lock(&self) -> Result<()> {
        let _ = self
            .transport
            .request("POST", &self.spath("appium/device/lock"), json!({}))?;
        Ok(())
    }

    pub fn unlock(&self) -> Result<()> {
        let _ = self
            .transport
            .request("POST", &self.spath("appium/device/unlock"), json!({}))?;
        Ok(())
    }

    pub fn is_locked(&self) -> Result<bool> {
        let val = self.transport.request(
            "POST",
            &self.spath("appium/device/is_locked"),
            json!({}),
        )?;
        Ok(val.as_bool().unwrap_or(false))
    }

    /// Explicit Selenium/Appium `WebDriverWait`-style polling wait until `predicate` returns `Ok(Some(T))`.
    pub fn wait_until<T>(
        &self,
        timeout: Duration,
        poll_interval: Duration,
        mut predicate: impl FnMut(&Self) -> Result<Option<T>>,
    ) -> Result<T> {
        let deadline = std::time::Instant::now() + timeout;
        loop {
            if let Some(val) = predicate(self)? {
                return Ok(val);
            }
            if std::time::Instant::now() >= deadline {
                return Err(AutomationError::timeout(format!(
                    "AppiumDriver::wait_until timed out after {}ms",
                    timeout.as_millis()
                )));
            }
            std::thread::sleep(poll_interval.max(Duration::from_millis(10)));
        }
    }

    pub fn hide_keyboard(&self) -> Result<()> {
        let _ = self.transport.request(
            "POST",
            &self.spath("appium/device/hide_keyboard"),
            json!({}),
        )?;
        Ok(())
    }

    pub fn is_keyboard_shown(&self) -> Result<bool> {
        let val = self.transport.request(
            "GET",
            &self.spath("appium/device/is_keyboard_shown"),
            Value::Null,
        )?;
        Ok(val.as_bool().unwrap_or(false))
    }

    pub fn display_density(&self) -> Result<u32> {
        let val = self.transport.request(
            "GET",
            &self.spath("appium/device/display_density"),
            Value::Null,
        )?;
        Ok(val.as_u64().unwrap_or(160) as u32)
    }

    pub fn alert_text(&self) -> Result<String> {
        let val = self
            .transport
            .request("GET", &self.spath("alert/text"), Value::Null)?;
        Ok(val.as_str().unwrap_or_default().to_owned())
    }

    pub fn accept_alert(&self) -> Result<()> {
        let _ = self
            .transport
            .request("POST", &self.spath("alert/accept"), json!({}))?;
        Ok(())
    }

    pub fn dismiss_alert(&self) -> Result<()> {
        let _ = self
            .transport
            .request("POST", &self.spath("alert/dismiss"), json!({}))?;
        Ok(())
    }

    pub fn send_alert_text(&self, text: &str) -> Result<()> {
        let _ = self.transport.request(
            "POST",
            &self.spath("alert/text"),
            json!({ "text": text }),
        )?;
        Ok(())
    }

    pub fn execute_script(&self, script: &str, args: Vec<Value>) -> Result<Value> {
        self.transport.request(
            "POST",
            &self.spath("execute/sync"),
            json!({ "script": script, "args": args }),
        )
    }

    pub fn log_types(&self) -> Result<Vec<String>> {
        let val = self
            .transport
            .request("GET", &self.spath("se/log/types"), Value::Null)?;
        Ok(val
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(ToOwned::to_owned)
                    .collect()
            })
            .unwrap_or_default())
    }

    pub fn get_log(&self, log_type: &str) -> Result<Vec<LogEntry>> {
        let val = self.transport.request(
            "POST",
            &self.spath("se/log"),
            json!({ "type": log_type }),
        )?;
        Ok(serde_json::from_value(val).unwrap_or_default())
    }

    // -------------------------------------------------------------------------
    // W3C WebDriver §14 Cookies
    // -------------------------------------------------------------------------

    pub fn cookies(&self) -> Result<Vec<Cookie>> {
        let val = self.transport.request("GET", &self.spath("cookie"), Value::Null)?;
        Ok(serde_json::from_value(val).unwrap_or_default())
    }

    pub fn cookie(&self, name: &str) -> Result<Cookie> {
        let enc = percent_encode_segment(name);
        let val = self
            .transport
            .request("GET", &self.spath(&format!("cookie/{enc}")), Value::Null)?;
        Ok(serde_json::from_value(val)?)
    }

    pub fn add_cookie(&self, cookie: &Cookie) -> Result<()> {
        let _ = self.transport.request(
            "POST",
            &self.spath("cookie"),
            json!({ "cookie": cookie }),
        )?;
        Ok(())
    }

    pub fn delete_cookie(&self, name: &str) -> Result<()> {
        let enc = percent_encode_segment(name);
        let _ = self
            .transport
            .request("DELETE", &self.spath(&format!("cookie/{enc}")), Value::Null)?;
        Ok(())
    }

    pub fn delete_all_cookies(&self) -> Result<()> {
        let _ = self
            .transport
            .request("DELETE", &self.spath("cookie"), Value::Null)?;
        Ok(())
    }
}

impl Drop for AppiumDriver {
    fn drop(&mut self) {
        if self.quit_on_drop {
            let _ = self.transport.request("DELETE", &self.spath(""), Value::Null);
        }
    }
}

/// W3C WebDriver / Appium element handle returned by [`AppiumDriver::find_element`].
#[derive(Clone)]
pub struct WebElement {
    transport: Transport,
    session_id: String,
    element_id: String,
}

impl WebElement {
    pub fn id(&self) -> &str {
        &self.element_id
    }

    fn epath(&self, suffix: &str) -> String {
        format!(
            "/session/{}/element/{}/{}",
            self.session_id,
            self.element_id,
            suffix.trim_start_matches('/')
        )
    }

    pub fn click(&self) -> Result<()> {
        let _ = self.transport.request("POST", &self.epath("click"), json!({}))?;
        Ok(())
    }

    pub fn clear(&self) -> Result<()> {
        let _ = self.transport.request("POST", &self.epath("clear"), json!({}))?;
        Ok(())
    }

    pub fn send_keys(&self, text: &str) -> Result<()> {
        let chars: Vec<String> = text.chars().map(|c| c.to_string()).collect();
        let _ = self.transport.request(
            "POST",
            &self.epath("value"),
            json!({ "text": text, "value": chars }),
        )?;
        Ok(())
    }

    pub fn text(&self) -> Result<String> {
        let val = self
            .transport
            .request("GET", &self.epath("text"), Value::Null)?;
        Ok(val.as_str().unwrap_or_default().to_owned())
    }

    pub fn tag_name(&self) -> Result<String> {
        let val = self
            .transport
            .request("GET", &self.epath("name"), Value::Null)?;
        Ok(val.as_str().unwrap_or_default().to_owned())
    }

    pub fn attribute(&self, name: &str) -> Result<Option<String>> {
        let enc = percent_encode_segment(name);
        let val = self
            .transport
            .request("GET", &self.epath(&format!("attribute/{enc}")), Value::Null)?;
        Ok(val.as_str().map(ToOwned::to_owned))
    }

    pub fn property(&self, name: &str) -> Result<Value> {
        let enc = percent_encode_segment(name);
        self.transport
            .request("GET", &self.epath(&format!("property/{enc}")), Value::Null)
    }

    pub fn css_value(&self, name: &str) -> Result<String> {
        let enc = percent_encode_segment(name);
        let val = self
            .transport
            .request("GET", &self.epath(&format!("css/{enc}")), Value::Null)?;
        Ok(val.as_str().unwrap_or_default().to_owned())
    }

    pub fn rect(&self) -> Result<Rect> {
        let val = self
            .transport
            .request("GET", &self.epath("rect"), Value::Null)?;
        Ok(serde_json::from_value(val)?)
    }

    pub fn location(&self) -> Result<(f64, f64)> {
        let val = self
            .transport
            .request("GET", &self.epath("location"), Value::Null)?;
        Ok((
            val.get("x").and_then(Value::as_f64).unwrap_or(0.0),
            val.get("y").and_then(Value::as_f64).unwrap_or(0.0),
        ))
    }

    pub fn size(&self) -> Result<(f64, f64)> {
        let val = self
            .transport
            .request("GET", &self.epath("size"), Value::Null)?;
        Ok((
            val.get("width").and_then(Value::as_f64).unwrap_or(0.0),
            val.get("height").and_then(Value::as_f64).unwrap_or(0.0),
        ))
    }

    pub fn submit(&self) -> Result<()> {
        let _ = self
            .transport
            .request("POST", &self.epath("submit"), json!({}))?;
        Ok(())
    }

    /// Returns `true` if the server reports `stale element reference` for this element handle.
    pub fn is_stale(&self) -> bool {
        match self.transport.request("GET", &self.epath("enabled"), Value::Null) {
            Err(AutomationError::Protocol(msg)) if msg.contains("stale element reference") => true,
            Err(AutomationError::NotFound(_)) => true,
            _ => false,
        }
    }

    pub fn is_selected(&self) -> Result<bool> {
        let val = self
            .transport
            .request("GET", &self.epath("selected"), Value::Null)?;
        Ok(val.as_bool().unwrap_or(false))
    }

    pub fn is_enabled(&self) -> Result<bool> {
        let val = self
            .transport
            .request("GET", &self.epath("enabled"), Value::Null)?;
        Ok(val.as_bool().unwrap_or(false))
    }

    pub fn is_displayed(&self) -> Result<bool> {
        let val = self
            .transport
            .request("GET", &self.epath("displayed"), Value::Null)?;
        Ok(val.as_bool().unwrap_or(false))
    }

    pub fn computed_role(&self) -> Result<String> {
        let val = self
            .transport
            .request("GET", &self.epath("computedrole"), Value::Null)?;
        Ok(val.as_str().unwrap_or_default().to_owned())
    }

    pub fn computed_label(&self) -> Result<String> {
        let val = self
            .transport
            .request("GET", &self.epath("computedlabel"), Value::Null)?;
        Ok(val.as_str().unwrap_or_default().to_owned())
    }

    pub fn screenshot_png(&self) -> Result<Vec<u8>> {
        let val = self
            .transport
            .request("GET", &self.epath("screenshot"), Value::Null)?;
        let b64 = val.as_str().unwrap_or_default();
        base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|e| AutomationError::protocol(format!("invalid element screenshot base64: {e}")))
    }

    pub fn screenshot_image(&self) -> Result<ImageBuffer> {
        ImageBuffer::from_png(&self.screenshot_png()?)
    }

    pub fn save_screenshot(&self, path: impl AsRef<Path>) -> Result<()> {
        let png = self.screenshot_png()?;
        if let Some(parent) = path.as_ref().parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, png)?;
        Ok(())
    }

    pub fn find_element(&self, by: By) -> Result<WebElement> {
        let (using, value) = by.to_wire();
        let val = self.transport.request(
            "POST",
            &self.epath("element"),
            json!({ "using": using, "value": value }),
        )?;
        let eid = extract_element_id(&val)?;
        Ok(WebElement {
            transport: self.transport.clone(),
            session_id: self.session_id.clone(),
            element_id: eid,
        })
    }

    pub fn find_elements(&self, by: By) -> Result<Vec<WebElement>> {
        let (using, value) = by.to_wire();
        let val = self.transport.request(
            "POST",
            &self.epath("elements"),
            json!({ "using": using, "value": value }),
        )?;
        let mut out = Vec::new();
        if let Some(arr) = val.as_array() {
            for item in arr {
                if let Ok(eid) = extract_element_id(item) {
                    out.push(WebElement {
                        transport: self.transport.clone(),
                        session_id: self.session_id.clone(),
                        element_id: eid,
                    });
                }
            }
        }
        Ok(out)
    }
}

fn extract_element_id(val: &Value) -> Result<String> {
    val.get(W3C_ELEMENT_KEY)
        .or_else(|| val.get(LEGACY_ELEMENT_KEY))
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
        .ok_or_else(|| AutomationError::protocol(format!("response is not a W3C element ref: {val}")))
}

fn parse_http_url(url: &str) -> Result<(String, String)> {
    let stripped = url
        .strip_prefix("http://")
        .ok_or_else(|| AutomationError::invalid_input(format!("expected http:// URL, got '{url}'")))?;
    let (host_port, base_path) = match stripped.find('/') {
        Some(idx) => (&stripped[..idx], stripped[idx..].trim_end_matches('/')),
        None => (stripped, ""),
    };
    let host_port = if host_port.contains(':') {
        host_port.to_owned()
    } else {
        format!("{host_port}:80")
    };
    Ok((host_port, base_path.to_owned()))
}

fn http_json_request(
    host_port: &str,
    base_path: &str,
    method: &str,
    path: &str,
    body: Value,
) -> Result<HttpResponse> {
    let mut stream = TcpStream::connect(host_port)
        .map_err(|e| AutomationError::transport(format!("HTTP connect to {host_port} failed: {e}")))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(60)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));

    let full_path = format!("{base_path}{path}");
    let body_bytes = if matches!(method, "POST" | "PUT" | "PATCH") {
        serde_json::to_vec(&body)?
    } else {
        Vec::new()
    };
    let req = format!(
        "{method} {full_path} HTTP/1.1\r\nHost: {host_port}\r\nAccept: application/json\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body_bytes.len()
    );
    stream.write_all(req.as_bytes())?;
    if !body_bytes.is_empty() {
        stream.write_all(&body_bytes)?;
    }
    stream.flush()?;

    let mut reader = BufReader::new(stream);
    let mut status_line = String::new();
    reader.read_line(&mut status_line)?;
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(500);

    let mut content_len: Option<usize> = None;
    let mut is_chunked = false;
    loop {
        let mut hline = String::new();
        if reader.read_line(&mut hline)? == 0 || hline.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = hline.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                content_len = v.trim().parse().ok();
            } else if k.eq_ignore_ascii_case("transfer-encoding")
                && v.to_ascii_lowercase().contains("chunked")
            {
                is_chunked = true;
            }
        }
    }

    let mut resp_bytes = Vec::new();
    if is_chunked {
        loop {
            let mut sz_line = String::new();
            if reader.read_line(&mut sz_line)? == 0 {
                break;
            }
            let hex = sz_line.trim().split(';').next().unwrap_or("0");
            let chunk_sz = usize::from_str_radix(hex, 16).unwrap_or(0);
            if chunk_sz == 0 {
                break;
            }
            let start = resp_bytes.len();
            resp_bytes.resize(start + chunk_sz, 0);
            reader.read_exact(&mut resp_bytes[start..])?;
            let mut crlf = [0u8; 2];
            let _ = reader.read_exact(&mut crlf);
        }
    } else if let Some(len) = content_len {
        resp_bytes.resize(len, 0);
        reader.read_exact(&mut resp_bytes)?;
    } else {
        reader.read_to_end(&mut resp_bytes)?;
    }
    let body: Value = serde_json::from_slice(&resp_bytes).unwrap_or(Value::Null);
    Ok(HttpResponse { status, body })
}

fn percent_encode_segment(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}
