//! FerroUI Semantic CDP Projection Bridge (`CdpBridgeServer`).
//!
//! Enables **unmodified Playwright** (JS/TS, Python, .NET, Java) and **Puppeteer** (CDP mode) to
//! test any native Desktop, Headless, Android, or iOS FerroUI application using every standard
//! web locator, auto-waiting assertion, input API, emulation command, and screenshot API:
//!
//! - `page.getByRole(...)`, `getByTestId(...)`, `getByPlaceholder(...)`, `getByLabel(...)`, `getByText(...)`
//! - `locator.click()`, `dblclick()`, `hover()`, `fill()`, `check()`, `uncheck()`, `press()`, `focus()`
//! - `expect(locator).toBeVisible()`, `toHaveText()`, `toHaveValue()`, `toBeChecked()`, `toBeDisabled()`
//! - `page.screenshot()` and `locator.screenshot()` (rendered directly by FerroUI's native renderer!)
//! - `page.setViewportSize(...)`, `page.emulateMedia({ colorScheme })` (dual-routed to FerroUI + Chromium!)
//! - `cdpSession.send("FerroUI.getSnapshot" | "FerroUI.invokeAction" | "FerroUI.visualAudit" | ...)`
//!
//! Architecture (zero hacks, zero regex-faked JS engines):
//! 1. Connects to FerroUI's native `DevToolsServer` (`FERROUI_CDP_PORT`) and launches a lightweight
//!    headless Chromium instance whose page DOM is live-projected from `FerroUI.getSnapshot` into
//!    semantic HTML/WAI-ARIA elements with exact `position: fixed` DIP geometry.
//! 2. Exposes a full Chrome DevTools Protocol HTTP + WebSocket endpoint (`/json/version`,
//!    `/json/list`, `/devtools/browser`, `/devtools/page/<id>`).
//! 3. Multiplexes CDP messages:
//!    - `Runtime.*` / `DOM.*` / `CSS.*` / `Accessibility.*` -> syncs Chromium DOM from FerroUI
//!      when dirty, executes on real Blink/V8, then flushes any DOM-initiated actions (`fill`,
//!      `focus`, `scrollIntoView`) back to FerroUI immediately.
//!    - `Input.*` -> routes directly to FerroUI's native `InputManager`.
//!    - `Page.captureScreenshot` (full and clipped) -> routes directly to FerroUI's native renderer.
//!    - `Emulation.setDeviceMetricsOverride` & `Emulation.setEmulatedMedia` -> routes to BOTH.
//!    - `FerroUI.*` -> routes directly to FerroUI's `DevToolsServer`.

use crate::driver::{find_chrome_executable, http_get_localhost, pick_free_port, LaunchConfig};
use crate::error::{AutomationError, Result};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command as ProcessCommand, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tungstenite::protocol::WebSocketConfig;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

const MAX_BRIDGE_WS_BYTES: usize = 32 * 1024 * 1024;

/// Routing classification for an incoming CDP method on the Semantic Projection Bridge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CdpRoute {
    /// Handled exclusively by FerroUI's native `DevToolsServer` (`Input.*`, `Page.captureScreenshot`, `FerroUI.*`, `Page.bringToFront`).
    FerroUiOnly,
    /// Applied to BOTH FerroUI's native `DevToolsServer` AND the headless Chromium projection (`Emulation.*`).
    DualRoute,
    /// Handled by headless Chromium Blink/V8 with pre-sync from FerroUI when dirty (`Runtime.*`, `DOM.*`, `CSS.*`, `Accessibility.*`, `Overlay.*`).
    ChromiumSynced,
    /// Forwarded directly to headless Chromium (`Target.*`, `Browser.*`, `Page.*`, `Network.*`, `Log.*`).
    ChromiumPassthrough,
}

/// Pure-Rust semantic HTML element classification for a projected FerroUI node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProjectedElement {
    /// Canonical HTML tag name (`"button"`, `"input"`, `"textarea"`, `"h1"`..`"h6"`, `"a"`, `"span"`, `"div"`).
    pub tag: &'static str,
    /// Optional `<input type="...">` subtype (`"checkbox"`, `"radio"`, `"text"`, `"password"`, `"range"`, `"number"`).
    pub input_type: Option<&'static str>,
    /// Explicit WAI-ARIA `role` attribute when not already implied by the native HTML tag.
    pub explicit_role: Option<&'static str>,
    /// True when the HTML element is void/atomic (e.g. `<input>`, `<textarea>`) and must not mount FerroUI template children.
    pub is_atomic: bool,
    /// True when the element accepts hit-testing (`pointer-events: auto`) for Playwright actionability.
    pub is_interactive: bool,
}

/// Deterministically classifies a CDP method + params into its [`CdpRoute`].
pub fn classify_cdp_method(method: &str, params: &Value) -> CdpRoute {
    if method.starts_with("FerroUI.") {
        return CdpRoute::FerroUiOnly;
    }
    match method {
        "Input.dispatchMouseEvent"
        | "Input.dispatchKeyEvent"
        | "Input.insertText"
        | "Input.dispatchTouchEvent"
        | "Input.emulateTouchFromMouseEvent"
        | "Page.captureScreenshot"
        | "Page.bringToFront"
        | "Page.reload" => CdpRoute::FerroUiOnly,
        "Page.navigate" => {
            if params
                .get("url")
                .and_then(Value::as_str)
                .is_some_and(|u| u.starts_with("ferroui://"))
            {
                CdpRoute::FerroUiOnly
            } else {
                CdpRoute::ChromiumPassthrough
            }
        }
        "Emulation.setDeviceMetricsOverride"
        | "Emulation.clearDeviceMetricsOverride"
        | "Emulation.setEmulatedMedia" => CdpRoute::DualRoute,
        m if m.starts_with("Runtime.")
            || m.starts_with("DOM.")
            || m.starts_with("CSS.")
            || m.starts_with("Accessibility.")
            || m.starts_with("Overlay.") =>
        {
            CdpRoute::ChromiumSynced
        }
        _ => CdpRoute::ChromiumPassthrough,
    }
}

/// Deterministically maps a FerroUI `SemanticNode` JSON descriptor to its canonical semantic HTML
/// element projection (tag, input subtype, ARIA role, atomic leaf flag, and pointer-events policy).
pub fn classify_semantic_element(node: &Value) -> ProjectedElement {
    let role = node.get("role").and_then(Value::as_str).unwrap_or("");
    let control_type = node
        .get("controlType")
        .and_then(Value::as_str)
        .unwrap_or("");
    let is_password = node
        .get("isPassword")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        || control_type.contains("Password");
    let multiline = node
        .get("multiline")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let heading_level = node.get("headingLevel").and_then(Value::as_u64);
    let is_dialog = node
        .get("isDialog")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let has_text = node
        .get("text")
        .and_then(Value::as_str)
        .is_some_and(|t| !t.is_empty());

    if is_dialog {
        return ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("dialog"),
            is_atomic: false,
            is_interactive: false,
        };
    }

    if let Some(level) = heading_level {
        let htag = match level {
            1 => "h1",
            2 => "h2",
            3 => "h3",
            4 => "h4",
            5 => "h5",
            _ => "h6",
        };
        return ProjectedElement {
            tag: htag,
            input_type: None,
            explicit_role: None,
            is_atomic: true,
            is_interactive: false,
        };
    }

    if control_type.eq_ignore_ascii_case("ToggleSwitch") || role.eq_ignore_ascii_case("switch") {
        return ProjectedElement {
            tag: "button",
            input_type: None,
            explicit_role: Some("switch"),
            is_atomic: false,
            is_interactive: true,
        };
    }

    match role.to_ascii_lowercase().as_str() {
        "button" => ProjectedElement {
            tag: "button",
            input_type: None,
            explicit_role: None,
            is_atomic: false,
            is_interactive: true,
        },
        "checkbox" => ProjectedElement {
            tag: "input",
            input_type: Some("checkbox"),
            explicit_role: None,
            is_atomic: true,
            is_interactive: true,
        },
        "radio" => ProjectedElement {
            tag: "input",
            input_type: Some("radio"),
            explicit_role: None,
            is_atomic: true,
            is_interactive: true,
        },
        "textbox" => {
            if is_password {
                ProjectedElement {
                    tag: "input",
                    input_type: Some("password"),
                    explicit_role: None,
                    is_atomic: true,
                    is_interactive: true,
                }
            } else if multiline {
                ProjectedElement {
                    tag: "textarea",
                    input_type: None,
                    explicit_role: None,
                    is_atomic: true,
                    is_interactive: true,
                }
            } else {
                ProjectedElement {
                    tag: "input",
                    input_type: Some("text"),
                    explicit_role: None,
                    is_atomic: true,
                    is_interactive: true,
                }
            }
        }
        "slider" => ProjectedElement {
            tag: "input",
            input_type: Some("range"),
            explicit_role: None,
            is_atomic: true,
            is_interactive: true,
        },
        "spinbutton" => ProjectedElement {
            tag: "input",
            input_type: Some("number"),
            explicit_role: None,
            is_atomic: true,
            is_interactive: true,
        },
        "link" => ProjectedElement {
            tag: "a",
            input_type: None,
            explicit_role: None,
            is_atomic: false,
            is_interactive: true,
        },
        "combobox" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("combobox"),
            is_atomic: false,
            is_interactive: true,
        },
        "listbox" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("listbox"),
            is_atomic: false,
            is_interactive: false,
        },
        "option" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("option"),
            is_atomic: false,
            is_interactive: true,
        },
        "tab" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("tab"),
            is_atomic: false,
            is_interactive: true,
        },
        "tablist" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("tablist"),
            is_atomic: false,
            is_interactive: false,
        },
        "menu" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("menu"),
            is_atomic: false,
            is_interactive: false,
        },
        "menubar" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("menubar"),
            is_atomic: false,
            is_interactive: false,
        },
        "menuitem" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("menuitem"),
            is_atomic: false,
            is_interactive: true,
        },
        "menuitemcheckbox" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("menuitemcheckbox"),
            is_atomic: false,
            is_interactive: true,
        },
        "progressbar" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("progressbar"),
            is_atomic: true,
            is_interactive: false,
        },
        "tree" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("tree"),
            is_atomic: false,
            is_interactive: false,
        },
        "treeitem" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("treeitem"),
            is_atomic: false,
            is_interactive: true,
        },
        "img" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("img"),
            is_atomic: true,
            is_interactive: false,
        },
        "status" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("status"),
            is_atomic: false,
            is_interactive: false,
        },
        "grid" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("grid"),
            is_atomic: false,
            is_interactive: false,
        },
        "row" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("row"),
            is_atomic: false,
            is_interactive: true,
        },
        "columnheader" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("columnheader"),
            is_atomic: false,
            is_interactive: true,
        },
        "dialog" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("dialog"),
            is_atomic: false,
            is_interactive: false,
        },
        _ => {
            if control_type == "TextBlock" || has_text {
                ProjectedElement {
                    tag: "span",
                    input_type: None,
                    explicit_role: None,
                    is_atomic: true,
                    is_interactive: false,
                }
            } else {
                ProjectedElement {
                    tag: "div",
                    input_type: None,
                    explicit_role: None,
                    is_atomic: false,
                    is_interactive: false,
                }
            }
        }
    }
}

/// Configuration for starting [`CdpBridgeServer`].
#[derive(Clone, Debug)]
pub struct CdpBridgeConfig {
    /// Existing FerroUI `DevToolsServer` base URL (`http://127.0.0.1:<port>`) or page WS URL.
    pub cdp_url: Option<String>,
    /// Optional FerroUI application launch configuration (started with `FERROUI_CDP_PORT=0`).
    pub launch: Option<LaunchConfig>,
    /// Loopback port for the bridge HTTP + WebSocket CDP server (`0` selects an ephemeral port).
    pub listen_port: u16,
    /// Optional explicit Chrome/Chromium executable path (auto-discovered when `None`).
    pub chrome_executable: Option<PathBuf>,
    /// Startup timeout for launching FerroUI and headless Chromium.
    pub startup_timeout: Duration,
    /// Minimum polling interval between automatic FerroUI -> Chromium snapshot & console syncs.
    pub sync_interval: Duration,
}

impl Default for CdpBridgeConfig {
    fn default() -> Self {
        Self {
            cdp_url: None,
            launch: None,
            listen_port: 0,
            chrome_executable: None,
            startup_timeout: Duration::from_secs(30),
            sync_interval: Duration::from_millis(75),
        }
    }
}

impl CdpBridgeConfig {
    /// Connects the bridge to an already-running FerroUI `DevToolsServer` (`http://127.0.0.1:<port>`).
    pub fn connect(cdp_url: impl Into<String>) -> Self {
        Self {
            cdp_url: Some(cdp_url.into()),
            ..Self::default()
        }
    }

    /// Launches a FerroUI application executable with `FERROUI_CDP_PORT=0` and bridges it automatically.
    pub fn launch(config: LaunchConfig) -> Self {
        Self {
            launch: Some(config),
            ..Self::default()
        }
    }

    pub fn listen_port(mut self, port: u16) -> Self {
        self.listen_port = port;
        self
    }

    pub fn chrome_executable(mut self, path: impl Into<PathBuf>) -> Self {
        self.chrome_executable = Some(path.into());
        self
    }

    pub fn startup_timeout(mut self, timeout: Duration) -> Self {
        self.startup_timeout = timeout;
        self
    }

    pub fn sync_interval(mut self, interval: Duration) -> Self {
        self.sync_interval = interval.max(Duration::from_millis(10));
        self
    }
}

/// Running FerroUI Semantic CDP Projection Bridge server.
///
/// Pass [`Self::http_url`] directly to:
/// - Playwright JS/TS: `await chromium.connectOverCDP(bridge.http_url())`
/// - Playwright Python: `playwright.chromium.connect_over_cdp(bridge.http_url())`
/// - Puppeteer: `await puppeteer.connect({ browserURL: bridge.http_url() })`
pub struct CdpBridgeServer {
    addr: SocketAddr,
    ferro_cdp_url: String,
    stop: Arc<AtomicBool>,
    chrome_child: Option<Child>,
    app_child: Option<Child>,
    user_data_dir: Option<PathBuf>,
}

impl CdpBridgeServer {
    /// Starts the Semantic CDP Projection Bridge (launches FerroUI if configured, launches
    /// headless Chromium, projects the live FerroUI UI tree, and serves CDP HTTP + WebSocket).
    pub fn start(config: CdpBridgeConfig) -> Result<Self> {
        let (ferro_http_url, ferro_ws_url, app_child) = if let Some(launch) = config.launch {
            let (http_url, child) = launch_ferroui_with_cdp(launch, config.startup_timeout)?;
            let ws_url = resolve_ferroui_page_ws(&http_url, config.startup_timeout)?;
            (http_url, ws_url, Some(child))
        } else if let Some(url) = config.cdp_url {
            let ws_url = if url.starts_with("ws://") || url.starts_with("wss://") {
                url.clone()
            } else {
                resolve_ferroui_page_ws(&url, config.startup_timeout)?
            };
            (url, ws_url, None)
        } else {
            return Err(AutomationError::invalid_input(
                "CdpBridgeConfig requires either `cdp_url` or `launch`",
            ));
        };

        let chrome_exe = config
            .chrome_executable
            .or_else(find_chrome_executable)
            .ok_or_else(|| {
                AutomationError::unsupported(
                    "Chrome/Chromium executable not found; install Chrome or set CHROME=/path/to/chrome",
                )
            })?;

        let (ferro_ws, _) = tungstenite::connect(&ferro_ws_url).map_err(|e| {
            AutomationError::transport(format!(
                "failed to connect to FerroUI CDP at {ferro_ws_url}: {e}"
            ))
        })?;
        // Enable FerroUI Log & Runtime streams so app logs project to browser console.
        let mut ferro_client = SimpleCdpClient::new(ferro_ws);
        let _ = ferro_client.call("Log.enable", json!({}));
        let _ = ferro_client.call("Runtime.enable", json!({}));
        let initial_snapshot = ferro_client
            .call("FerroUI.getSnapshot", json!({}))
            .unwrap_or_else(|_| json!({ "width": 1024, "height": 768, "nodes": [] }));
        let init_w = initial_snapshot
            .get("width")
            .and_then(Value::as_f64)
            .map(|v| v.round().max(200.0) as u32)
            .unwrap_or(1024);
        let init_h = initial_snapshot
            .get("height")
            .and_then(Value::as_f64)
            .map(|v| v.round().max(200.0) as u32)
            .unwrap_or(768);

        let chrome_port = pick_free_port()?;
        let user_data_dir = std::env::temp_dir().join(format!(
            "ferroui-cdp-bridge-{}-{}",
            std::process::id(),
            chrome_port
        ));
        let _ = std::fs::create_dir_all(&user_data_dir);

        let mut chrome_cmd = ProcessCommand::new(&chrome_exe);
        chrome_cmd
            .args([
                "--headless=new",
                &format!("--remote-debugging-port={chrome_port}"),
                &format!("--user-data-dir={}", user_data_dir.display()),
                &format!("--window-size={init_w},{init_h}"),
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-background-timer-throttling",
                "--disable-renderer-backgrounding",
                "--disable-backgrounding-occluded-windows",
                "--disable-extensions",
                "--disable-gpu",
                "about:blank",
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(target_os = "linux")]
        {
            chrome_cmd.arg("--no-sandbox");
            chrome_cmd.arg("--disable-dev-shm-usage");
        }
        let chrome_child = chrome_cmd.spawn().map_err(|e| {
            AutomationError::transport(format!(
                "failed to launch headless Chromium ({}): {e}",
                chrome_exe.display()
            ))
        })?;

        let (chrome_browser_ws, chrome_page_ws, main_frame_id) =
            wait_for_chrome_endpoints(chrome_port, config.startup_timeout)?;

        let (ctrl_ws_raw, _) = tungstenite::connect(&chrome_page_ws).map_err(|e| {
            AutomationError::transport(format!(
                "failed to connect controller WebSocket to Chromium at {chrome_page_ws}: {e}"
            ))
        })?;
        let mut ctrl = SimpleCdpClient::new(ctrl_ws_raw);
        let _ = ctrl.call("Page.enable", json!({}));
        let _ = ctrl.call("Runtime.enable", json!({}));
        let _ = ctrl.call(
            "Emulation.setDeviceMetricsOverride",
            json!({
                "width": init_w,
                "height": init_h,
                "deviceScaleFactor": 1,
                "mobile": false
            }),
        );
        let _ = ctrl.call(
            "Page.addScriptToEvaluateOnNewDocument",
            json!({ "source": PROJECTION_RUNTIME_JS }),
        );
        let _ = ctrl.call(
            "Page.setDocumentContent",
            json!({ "frameId": main_frame_id, "html": PROJECTION_PAGE_HTML }),
        );
        let _ = ctrl.call(
            "Runtime.evaluate",
            json!({ "expression": PROJECTION_RUNTIME_JS }),
        );

        let mut backend = BridgeBackend {
            ferro: ferro_client,
            ctrl,
            chrome_port,
            chrome_browser_ws,
            chrome_page_ws,
            main_frame_id,
            dirty: true,
            sync_interval: config.sync_interval.max(Duration::from_millis(10)),
            last_sync: Instant::now() - Duration::from_secs(10),
            last_snapshot_json: String::new(),
            last_title: String::new(),
            current_url: "ferroui://app".to_owned(),
            next_nav_seq: 1,
        };
        let _ = backend.sync_from_ferroui(true);

        let listener = TcpListener::bind(SocketAddr::new(
            IpAddr::V4(Ipv4Addr::LOCALHOST),
            config.listen_port,
        ))?;
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?;
        let stop = Arc::new(AtomicBool::new(false));

        let shared = Arc::new(Mutex::new(backend));
        let stop_bg = stop.clone();
        let shared_bg = shared.clone();
        thread::Builder::new()
            .name("FerroUI CDP Bridge".to_owned())
            .spawn(move || {
                while !stop_bg.load(Ordering::Acquire) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let st = shared_bg.clone();
                            let conn_stop = stop_bg.clone();
                            let _ = thread::Builder::new()
                                .name("FerroUI CDP Bridge Conn".to_owned())
                                .spawn(move || serve_bridge_conn(stream, addr, st, conn_stop));
                        }
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(4));
                        }
                        Err(_) => {
                            thread::sleep(Duration::from_millis(15));
                        }
                    }
                }
            })?;

        Ok(Self {
            addr,
            ferro_cdp_url: ferro_http_url,
            stop,
            chrome_child: Some(chrome_child),
            app_child,
            user_data_dir: Some(user_data_dir),
        })
    }

    /// Loopback socket address of the CDP bridge (`127.0.0.1:<port>`).
    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    /// HTTP base URL (`http://127.0.0.1:<port>`) accepted by `chromium.connectOverCDP` and `puppeteer.connect({ browserURL })`.
    pub fn http_url(&self) -> String {
        format!("http://{}", self.addr)
    }

    /// Browser-level WebSocket debugger URL (`ws://127.0.0.1:<port>/devtools/browser`).
    pub fn browser_ws_url(&self) -> String {
        format!("ws://{}/devtools/browser", self.addr)
    }

    /// Underlying FerroUI `DevToolsServer` URL.
    pub fn ferroui_cdp_url(&self) -> &str {
        &self.ferro_cdp_url
    }

    /// Stops accepting new CDP clients.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Release);
    }
}

impl Drop for CdpBridgeServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(mut child) = self.chrome_child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(mut app) = self.app_child.take() {
            let _ = app.kill();
            let _ = app.wait();
        }
        if let Some(dir) = self.user_data_dir.take() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

// =============================================================================
// Backend State & Synchronous Two-Way Projection Engine
// =============================================================================

struct SimpleCdpClient {
    ws: WebSocket<MaybeTlsStream<TcpStream>>,
    next_id: u64,
    queued_events: Vec<Value>,
}

impl SimpleCdpClient {
    fn new(ws: WebSocket<MaybeTlsStream<TcpStream>>) -> Self {
        Self {
            ws,
            next_id: 1,
            queued_events: Vec::new(),
        }
    }

    fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        let id = self.next_id;
        self.next_id += 1;
        let payload = json!({ "id": id, "method": method, "params": params });
        self.ws
            .send(Message::Text(payload.to_string().into()))
            .map_err(|e| AutomationError::transport(format!("CDP send {method} failed: {e}")))?;
        loop {
            let msg = self
                .ws
                .read()
                .map_err(|e| AutomationError::transport(format!("CDP read {method} failed: {e}")))?;
            match msg {
                Message::Text(text) => {
                    let val: Value = serde_json::from_str(&text)?;
                    if val.get("id").and_then(Value::as_u64) == Some(id) {
                        if let Some(err) = val.get("error") {
                            let msg_str = err
                                .get("message")
                                .and_then(Value::as_str)
                                .unwrap_or("CDP error");
                            return Err(AutomationError::protocol(format!("{method}: {msg_str}")));
                        }
                        return Ok(val.get("result").cloned().unwrap_or_else(|| json!({})));
                    }
                    if val.get("method").is_some() {
                        self.queued_events.push(val);
                    }
                }
                Message::Ping(p) => {
                    let _ = self.ws.send(Message::Pong(p));
                }
                Message::Close(_) => {
                    return Err(AutomationError::transport("CDP WebSocket closed"));
                }
                _ => {}
            }
        }
    }

    fn take_events(&mut self) -> Vec<Value> {
        std::mem::take(&mut self.queued_events)
    }
}

struct BridgeBackend {
    ferro: SimpleCdpClient,
    ctrl: SimpleCdpClient,
    chrome_port: u16,
    chrome_browser_ws: String,
    chrome_page_ws: String,
    main_frame_id: String,
    dirty: bool,
    sync_interval: Duration,
    last_sync: Instant,
    last_snapshot_json: String,
    last_title: String,
    current_url: String,
    next_nav_seq: u64,
}

impl BridgeBackend {
    fn sync_from_ferroui(&mut self, force: bool) -> Result<()> {
        if !force && !self.dirty && self.last_sync.elapsed() < self.sync_interval {
            return Ok(());
        }
        let mut snapshot = self.ferro.call("FerroUI.getSnapshot", json!({}))?;
        if let Some(obj) = snapshot.as_object_mut() {
            // `revision` increments on every snapshot call; ignore it for change detection
            // so idle polls never trigger redundant V8 projections or Blink style recalcs.
            obj.remove("revision");
        }
        let snap_json = serde_json::to_string(&snapshot)?;
        if let Some(title) = snapshot.get("title").and_then(Value::as_str) {
            self.last_title = title.to_owned();
        }
        if force || snap_json != self.last_snapshot_json {
            let expr = format!(
                "(function(snap){{ if(typeof window.__ferrouiProject!=='function'){{ {runtime} }} return window.__ferrouiProject(snap); }})({snap_json})",
                runtime = PROJECTION_RUNTIME_JS
            );
            let _ = self
                .ctrl
                .call("Runtime.evaluate", json!({ "expression": expr, "returnByValue": true }));
            self.last_snapshot_json = snap_json;
        }
        // Mirror FerroUI framework logs into the Chromium page console so Playwright/Puppeteer
        // `page.on("console", ...)` listeners receive real FerroUI logs automatically.
        for ev in self.ferro.take_events() {
            let method = ev.get("method").and_then(Value::as_str).unwrap_or("");
            if method == "Log.entryAdded" {
                if let Some(entry) = ev.get("params").and_then(|p| p.get("entry")) {
                    let level = entry.get("level").and_then(Value::as_str).unwrap_or("info");
                    let text = entry.get("text").and_then(Value::as_str).unwrap_or("");
                    let console_fn = match level {
                        "error" => "error",
                        "warning" | "warn" => "warn",
                        _ => "log",
                    };
                    let js = format!(
                        "console.{console_fn}({})",
                        serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_owned())
                    );
                    let _ = self.ctrl.call("Runtime.evaluate", json!({ "expression": js }));
                }
            }
        }
        self.dirty = false;
        self.last_sync = Instant::now();
        Ok(())
    }

    /// Drains any DOM-initiated actions (`fill`, `focus`, `scrollIntoView`, range input) recorded by
    /// the projected page, executes them synchronously on FerroUI, and immediately refreshes the DOM.
    fn drain_dom_actions_and_resync(&mut self) {
        let res = self.ctrl.call(
            "Runtime.evaluate",
            json!({
                "expression": "(window.__ferrouiPendingActions && window.__ferrouiPendingActions.length) ? window.__ferrouiPendingActions.splice(0) : []",
                "returnByValue": true
            }),
        );
        let Ok(val) = res else {
            return;
        };
        let Some(actions) = val
            .get("result")
            .and_then(|r| r.get("value"))
            .and_then(Value::as_array)
        else {
            return;
        };
        if actions.is_empty() {
            return;
        }
        for act in actions {
            let kind = act.get("kind").and_then(Value::as_str).unwrap_or("");
            let Some(node_id) = act.get("nodeId").and_then(Value::as_u64) else {
                continue;
            };
            match kind {
                "setValue" => {
                    let value = act.get("value").and_then(Value::as_str).unwrap_or("");
                    let _ = self.ferro.call(
                        "FerroUI.invokePattern",
                        json!({
                            "nodeId": node_id,
                            "pattern": "set_value",
                            "value": value
                        }),
                    );
                }
                "setRangeValue" => {
                    if let Some(num) = act
                        .get("value")
                        .and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok())))
                    {
                        let _ = self.ferro.call(
                            "FerroUI.invokePattern",
                            json!({
                                "nodeId": node_id,
                                "pattern": "set_range_value",
                                "rangeValue": num
                            }),
                        );
                    }
                }
                "focus" => {
                    let _ = self.ferro.call("DOM.focus", json!({ "nodeId": node_id }));
                }
                "scrollIntoView" => {
                    let _ = self
                        .ferro
                        .call("DOM.scrollIntoViewIfNeeded", json!({ "nodeId": node_id }));
                }
                _ => {}
            }
        }
        self.dirty = true;
        let _ = self.sync_from_ferroui(true);
    }

    fn execute_ferroui_only(&mut self, method: &str, params: Value) -> Result<Value> {
        if method == "Page.navigate" {
            if let Some(url) = params.get("url").and_then(Value::as_str) {
                self.current_url = url.to_owned();
            }
            let _ = self.ferro.call(method, params)?;
            self.dirty = true;
            let _ = self.sync_from_ferroui(true);
            let seq = self.next_nav_seq;
            self.next_nav_seq = self.next_nav_seq.saturating_add(1);
            return Ok(json!({
                "frameId": self.main_frame_id,
                "loaderId": format!("ferroui-nav-{seq}")
            }));
        }
        if method == "Page.reload" {
            let _ = self.ferro.call(method, params);
            self.dirty = true;
            let _ = self.sync_from_ferroui(true);
            let seq = self.next_nav_seq;
            self.next_nav_seq = self.next_nav_seq.saturating_add(1);
            return Ok(json!({
                "frameId": self.main_frame_id,
                "loaderId": format!("ferroui-reload-{seq}"),
                "url": self.current_url
            }));
        }
        let res = self.ferro.call(method, params.clone())?;
        let mutates = method.starts_with("Input.")
            || matches!(
                method,
                "FerroUI.invokeAction" | "FerroUI.invokePattern" | "FerroUI.setProperty"
            );
        if mutates {
            self.dirty = true;
            let should_sync_now = match method {
                "Input.dispatchMouseEvent" => {
                    params.get("type").and_then(Value::as_str) != Some("mouseMoved")
                }
                "Input.dispatchKeyEvent" => {
                    params.get("type").and_then(Value::as_str) != Some("rawKeyDown")
                }
                _ => true,
            };
            if should_sync_now {
                let _ = self.sync_from_ferroui(true);
            }
        }
        Ok(res)
    }

    fn apply_dual_to_ferroui(&mut self, method: &str, params: &Value) {
        let _ = self.ferro.call(method, params.clone());
        self.dirty = true;
    }
}

// =============================================================================
// HTTP & Full-Duplex WebSocket CDP Multiplexer
// =============================================================================

struct PrefixedStream {
    prefix: Vec<u8>,
    offset: usize,
    stream: TcpStream,
}

impl Read for PrefixedStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.offset < self.prefix.len() {
            let n = (self.prefix.len() - self.offset).min(buf.len());
            buf[..n].copy_from_slice(&self.prefix[self.offset..self.offset + n]);
            self.offset += n;
            return Ok(n);
        }
        self.stream.read(buf)
    }
}

impl Write for PrefixedStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.stream.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

fn serve_bridge_conn(
    stream: TcpStream,
    bridge_addr: SocketAddr,
    backend: Arc<Mutex<BridgeBackend>>,
    stop: Arc<AtomicBool>,
) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));

    let Ok(mut writer) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(stream);

    let mut raw_head = Vec::with_capacity(512);
    let mut req_line = String::new();
    if reader.read_line(&mut req_line).unwrap_or(0) == 0 {
        return;
    }
    raw_head.extend_from_slice(req_line.as_bytes());
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("GET").to_owned();
    let path = parts.next().unwrap_or("/").to_owned();
    let clean_path = path.split('?').next().unwrap_or(&path).trim_end_matches('/');

    let mut is_ws_upgrade = false;
    loop {
        let mut hline = String::new();
        if reader.read_line(&mut hline).unwrap_or(0) == 0 {
            return;
        }
        raw_head.extend_from_slice(hline.as_bytes());
        let h = hline.trim();
        if h.is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            if k.eq_ignore_ascii_case("upgrade") && v.to_ascii_lowercase().contains("websocket") {
                is_ws_upgrade = true;
            }
        }
    }

    if method.eq_ignore_ascii_case("GET") && is_ws_upgrade {
        let upstream_ws_url = {
            let Ok(guard) = backend.lock() else { return };
            if clean_path.starts_with("/devtools/browser") {
                guard.chrome_browser_ws.clone()
            } else if clean_path.starts_with("/devtools/page") {
                guard.chrome_page_ws.clone()
            } else {
                let _ = write_http_json(
                    &mut writer,
                    404,
                    &json!({ "error": format!("unknown CDP WebSocket path: {clean_path}") }),
                );
                return;
            }
        };
        let leftover = reader.buffer().to_vec();
        let raw_stream = reader.into_inner();
        drop(writer);
        raw_head.extend_from_slice(&leftover);
        let prefixed = PrefixedStream {
            prefix: raw_head,
            offset: 0,
            stream: raw_stream,
        };
        let _ = run_cdp_ws_proxy(prefixed, &upstream_ws_url, backend, stop);
        return;
    }

    // Standard Chrome DevTools Protocol HTTP discovery endpoints (`/json/version`, `/json/list`, `/json`, `/json/protocol`).
    let (chrome_port, title) = {
        let Ok(mut guard) = backend.lock() else { return };
        let _ = guard.sync_from_ferroui(false);
        (guard.chrome_port, guard.last_title.clone())
    };
    match clean_path {
        "/json/version" => {
            let body = http_get_localhost(chrome_port, "/json/version")
                .ok()
                .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                .unwrap_or_else(|| json!({}));
            let mut obj = body.as_object().cloned().unwrap_or_default();
            obj.insert(
                "Browser".to_owned(),
                Value::String(format!("FerroUI-CDP-Bridge/{}", env!("CARGO_PKG_VERSION"))),
            );
            obj.insert("Protocol-Version".to_owned(), Value::String("1.3".to_owned()));
            obj.insert(
                "webSocketDebuggerUrl".to_owned(),
                Value::String(format!("ws://{bridge_addr}/devtools/browser")),
            );
            let _ = write_http_json(&mut writer, 200, &Value::Object(obj));
        }
        "/json" | "/json/list" => {
            let body = http_get_localhost(chrome_port, "/json/list")
                .ok()
                .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                .unwrap_or_else(|| json!([]));
            let mut targets = body.as_array().cloned().unwrap_or_default();
            for t in &mut targets {
                if let Some(obj) = t.as_object_mut() {
                    if obj.get("type").and_then(Value::as_str) == Some("page") {
                        let id = obj
                            .get("id")
                            .and_then(Value::as_str)
                            .unwrap_or("1")
                            .to_owned();
                        if !title.is_empty() {
                            obj.insert("title".to_owned(), Value::String(title.clone()));
                        }
                        obj.insert(
                            "webSocketDebuggerUrl".to_owned(),
                            Value::String(format!("ws://{bridge_addr}/devtools/page/{id}")),
                        );
                    }
                }
            }
            let _ = write_http_json(&mut writer, 200, &Value::Array(targets));
        }
        "/json/protocol" => {
            let body = http_get_localhost(chrome_port, "/json/protocol")
                .ok()
                .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                .unwrap_or_else(|| json!({ "version": { "major": "1", "minor": "3" }, "domains": [] }));
            let _ = write_http_json(&mut writer, 200, &body);
        }
        _ => {
            let _ = write_http_json(
                &mut writer,
                404,
                &json!({ "error": format!("unknown endpoint {clean_path}") }),
            );
        }
    }
}

fn write_http_json(writer: &mut TcpStream, status: u16, value: &Value) -> io::Result<()> {
    let bytes = serde_json::to_vec(value).unwrap_or_else(|_| b"{}".to_vec());
    let reason = if status == 200 { "OK" } else { "Not Found" };
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-cache\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n",
        bytes.len()
    );
    writer.write_all(header.as_bytes())?;
    writer.write_all(&bytes)?;
    writer.flush()
}

fn run_cdp_ws_proxy(
    client_stream: PrefixedStream,
    upstream_ws_url: &str,
    backend: Arc<Mutex<BridgeBackend>>,
    stop: Arc<AtomicBool>,
) -> io::Result<()> {
    let ws_cfg = WebSocketConfig::default()
        .max_message_size(Some(MAX_BRIDGE_WS_BYTES))
        .max_frame_size(Some(MAX_BRIDGE_WS_BYTES));
    let mut client_ws = tungstenite::accept_with_config(client_stream, Some(ws_cfg))
        .map_err(|e| io::Error::other(e.to_string()))?;
    let (mut chrome_ws, _) =
        tungstenite::connect(upstream_ws_url).map_err(|e| io::Error::other(e.to_string()))?;

    client_ws
        .get_mut()
        .stream
        .set_read_timeout(Some(Duration::from_millis(2)))?;
    if let MaybeTlsStream::Plain(tcp) = chrome_ws.get_mut() {
        let _ = tcp.set_read_timeout(Some(Duration::from_millis(2)));
        let _ = tcp.set_nodelay(true);
    }

    let mut post_eval_ids: HashSet<u64> = HashSet::new();
    let mut next_internal_id: u64 = 1_900_000_000;
    let mut pending_dom_probes: HashMap<u64, (&'static str, String)> = HashMap::new();
    let mut last_idle_sync = Instant::now();

    while !stop.load(Ordering::Acquire) {
        // 1. Drain client -> FerroUI / Chromium commands.
        let mut client_activity = false;
        loop {
            match client_ws.read() {
                Ok(Message::Text(txt)) => {
                    client_activity = true;
                    let Ok(msg) = serde_json::from_str::<Value>(txt.as_str()) else {
                        let _ = chrome_ws.send(Message::Text(txt));
                        continue;
                    };
                    let id = msg.get("id").and_then(Value::as_u64);
                    let session_id = msg.get("sessionId").and_then(Value::as_str);
                    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
                    let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));

                    match classify_cdp_method(method, &params) {
                        CdpRoute::FerroUiOnly => {
                            let is_reload = method == "Page.reload";
                            let nav_url = (method == "Page.navigate")
                                .then(|| {
                                    params
                                        .get("url")
                                        .and_then(Value::as_str)
                                        .map(ToOwned::to_owned)
                                })
                                .flatten();
                            let reply = {
                                let Ok(mut b) = backend.lock() else { break };
                                b.execute_ferroui_only(method, params)
                            };
                            let nav_ok = reply.as_ref().ok().cloned();
                            let client_reply = if is_reload {
                                reply.map(|_| json!({}))
                            } else {
                                reply
                            };
                            if let Some(req_id) = id {
                                let resp = build_cdp_reply(req_id, session_id, client_reply);
                                if client_ws.send(Message::Text(resp.to_string().into())).is_err() {
                                    return Ok(());
                                }
                            }
                            let lifecycle_url = nav_url.or_else(|| {
                                if is_reload {
                                    nav_ok.as_ref().map(|r| {
                                        r.get("url")
                                            .and_then(Value::as_str)
                                            .unwrap_or("ferroui://app")
                                            .to_owned()
                                    })
                                } else {
                                    None
                                }
                            });
                            if let (Some(url), Some(res)) = (lifecycle_url, nav_ok) {
                                let frame_id = res
                                    .get("frameId")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_owned();
                                let loader_id = res
                                    .get("loaderId")
                                    .and_then(Value::as_str)
                                    .unwrap_or("ferroui-navigation")
                                    .to_owned();
                                let mut events = [
                                    json!({
                                        "method": "Page.frameNavigated",
                                        "params": {
                                            "frame": {
                                                "id": frame_id,
                                                "loaderId": loader_id,
                                                "url": url,
                                                "securityOrigin": "ferroui://",
                                                "mimeType": "text/html"
                                            }
                                        }
                                    }),
                                    json!({
                                        "method": "Page.lifecycleEvent",
                                        "params": {
                                            "frameId": frame_id,
                                            "loaderId": loader_id,
                                            "name": "commit",
                                            "timestamp": 0.0
                                        }
                                    }),
                                    json!({
                                        "method": "Page.lifecycleEvent",
                                        "params": {
                                            "frameId": frame_id,
                                            "loaderId": loader_id,
                                            "name": "DOMContentLoaded",
                                            "timestamp": 0.0
                                        }
                                    }),
                                    json!({
                                        "method": "Page.domContentEventFired",
                                        "params": { "timestamp": 0.0 }
                                    }),
                                    json!({
                                        "method": "Page.lifecycleEvent",
                                        "params": {
                                            "frameId": frame_id,
                                            "loaderId": loader_id,
                                            "name": "load",
                                            "timestamp": 0.0
                                        }
                                    }),
                                    json!({
                                        "method": "Page.loadEventFired",
                                        "params": { "timestamp": 0.0 }
                                    }),
                                    json!({
                                        "method": "Page.frameStoppedLoading",
                                        "params": { "frameId": frame_id }
                                    }),
                                ];
                                for ev in &mut events {
                                    if let Some(sid) = session_id {
                                        ev["sessionId"] = Value::String(sid.to_owned());
                                    }
                                    if client_ws.send(Message::Text(ev.to_string().into())).is_err()
                                    {
                                        return Ok(());
                                    }
                                }
                            }
                        }
                        CdpRoute::DualRoute => {
                            if let Ok(mut b) = backend.lock() {
                                b.apply_dual_to_ferroui(method, &params);
                            }
                            if chrome_ws.send(Message::Text(txt)).is_err() {
                                return Ok(());
                            }
                        }
                        CdpRoute::ChromiumSynced => {
                            if let Ok(mut b) = backend.lock() {
                                let _ = b.sync_from_ferroui(false);
                            }
                            let ferro_dom_mirror = match method {
                                "DOM.scrollIntoViewIfNeeded" => Some("DOM.scrollIntoViewIfNeeded"),
                                "DOM.focus" => Some("DOM.focus"),
                                _ => None,
                            };
                            if let Some(ferro_method) = ferro_dom_mirror {
                                let mut desc_params = Map::new();
                                for key in ["objectId", "nodeId", "backendNodeId"] {
                                    if let Some(v) = params.get(key) {
                                        desc_params.insert(key.to_owned(), v.clone());
                                    }
                                }
                                if !desc_params.is_empty() {
                                    desc_params.insert("depth".to_owned(), json!(0));
                                    let probe_id = next_internal_id;
                                    next_internal_id = next_internal_id.saturating_add(1);
                                    let mut probe = json!({
                                        "id": probe_id,
                                        "method": "DOM.describeNode",
                                        "params": Value::Object(desc_params),
                                    });
                                    if let Some(sid) = session_id {
                                        probe["sessionId"] = Value::String(sid.to_owned());
                                    }
                                    pending_dom_probes
                                        .insert(probe_id, (ferro_method, txt.to_string()));
                                    if chrome_ws
                                        .send(Message::Text(probe.to_string().into()))
                                        .is_err()
                                    {
                                        return Ok(());
                                    }
                                    continue;
                                }
                            }
                            if let Some(req_id) = id {
                                if matches!(
                                    method,
                                    "Runtime.callFunctionOn"
                                        | "Runtime.evaluate"
                                        | "DOM.scrollIntoViewIfNeeded"
                                        | "DOM.focus"
                                ) {
                                    post_eval_ids.insert(req_id);
                                }
                            }
                            if chrome_ws.send(Message::Text(txt)).is_err() {
                                return Ok(());
                            }
                        }
                        CdpRoute::ChromiumPassthrough => {
                            if chrome_ws.send(Message::Text(txt)).is_err() {
                                return Ok(());
                            }
                        }
                    }
                }
                Ok(Message::Ping(p)) => {
                    let _ = client_ws.send(Message::Pong(p));
                }
                Ok(Message::Close(_)) => {
                    let _ = chrome_ws.close(None);
                    return Ok(());
                }
                Ok(_) => {}
                Err(tungstenite::Error::Io(e))
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    break;
                }
                Err(_) => return Ok(()),
            }
        }

        // 2. Drain Chromium -> client responses and events.
        let mut chrome_activity = false;
        loop {
            match chrome_ws.read() {
                Ok(Message::Text(txt)) => {
                    chrome_activity = true;
                    if !pending_dom_probes.is_empty() || !post_eval_ids.is_empty() {
                        if let Ok(val) = serde_json::from_str::<Value>(txt.as_str()) {
                            if let Some(resp_id) = val.get("id").and_then(Value::as_u64) {
                                if let Some((ferro_method, orig_txt)) =
                                    pending_dom_probes.remove(&resp_id)
                                {
                                    if let Some(ferro_id) = extract_ferroui_node_id(&val) {
                                        if let Ok(mut b) = backend.lock() {
                                            let _ = b
                                                .ferro
                                                .call(ferro_method, json!({ "nodeId": ferro_id }));
                                            b.dirty = true;
                                            let _ = b.sync_from_ferroui(true);
                                        }
                                    }
                                    if chrome_ws.send(Message::Text(orig_txt.into())).is_err() {
                                        return Ok(());
                                    }
                                    continue;
                                }
                                if post_eval_ids.remove(&resp_id) {
                                    if let Ok(mut b) = backend.lock() {
                                        b.drain_dom_actions_and_resync();
                                    }
                                }
                            }
                        }
                    }
                    if client_ws.send(Message::Text(txt)).is_err() {
                        return Ok(());
                    }
                }
                Ok(Message::Ping(p)) => {
                    let _ = chrome_ws.send(Message::Pong(p));
                }
                Ok(Message::Close(_)) => {
                    let _ = client_ws.close(None);
                    return Ok(());
                }
                Ok(_) => {}
                Err(tungstenite::Error::Io(e))
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    break;
                }
                Err(_) => return Ok(()),
            }
        }

        if !client_activity && !chrome_activity {
            if last_idle_sync.elapsed() >= Duration::from_millis(50) {
                if let Ok(mut b) = backend.try_lock() {
                    let _ = b.sync_from_ferroui(false);
                }
                last_idle_sync = Instant::now();
            }
            thread::sleep(Duration::from_millis(1));
        }
    }
    Ok(())
}

fn extract_ferroui_node_id(describe_resp: &Value) -> Option<u64> {
    let attrs = describe_resp
        .get("result")?
        .get("node")?
        .get("attributes")?
        .as_array()?;
    for [key, val] in attrs.as_chunks::<2>().0 {
        if key.as_str() == Some("data-ferroui-node-id") {
            if let Some(raw) = val.as_str() {
                if let Ok(id) = raw.parse::<u64>() {
                    return Some(id);
                }
            }
        }
    }
    None
}

fn build_cdp_reply(id: u64, session_id: Option<&str>, outcome: Result<Value>) -> Value {
    let mut obj = Map::new();
    obj.insert("id".to_owned(), json!(id));
    if let Some(sid) = session_id {
        obj.insert("sessionId".to_owned(), Value::String(sid.to_owned()));
    }
    match outcome {
        Ok(res) => {
            obj.insert("result".to_owned(), res);
        }
        Err(err) => {
            obj.insert(
                "error".to_owned(),
                json!({ "code": -32000, "message": err.to_string() }),
            );
        }
    }
    Value::Object(obj)
}

// =============================================================================
// Process Launch & Endpoint Discovery Helpers
// =============================================================================

fn launch_ferroui_with_cdp(config: LaunchConfig, timeout: Duration) -> Result<(String, Child)> {
    let mut cmd = ProcessCommand::new(&config.executable);
    cmd.args(&config.args)
        .env("FERROUI_CDP_PORT", "0")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = &config.working_dir {
        cmd.current_dir(dir);
    }
    for (k, v) in &config.env {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().map_err(|e| {
        AutomationError::transport(format!(
            "failed to spawn FerroUI app {}: {e}",
            config.executable.display()
        ))
    })?;

    let discovered: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let logs: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    if let Some(stdout) = child.stdout.take() {
        spawn_cdp_scanner(stdout, discovered.clone(), logs.clone());
    }
    if let Some(stderr) = child.stderr.take() {
        spawn_cdp_scanner(stderr, discovered.clone(), logs.clone());
    }

    let started = Instant::now();
    loop {
        if let Some(url) = discovered.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            return Ok((url, child));
        }
        if let Ok(Some(status)) = child.try_wait() {
            let tail = logs
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .join("\n");
            return Err(AutomationError::transport(format!(
                "FerroUI app exited early ({status}) before announcing CDP URL:\n{tail}"
            )));
        }
        if started.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            let tail = logs
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .join("\n");
            return Err(AutomationError::timeout(format!(
                "timed out waiting for FerroUI CDP URL from {}:\n{tail}",
                config.executable.display()
            )));
        }
        thread::sleep(Duration::from_millis(25));
    }
}

fn spawn_cdp_scanner<R: Read + Send + 'static>(
    reader: R,
    discovered: Arc<Mutex<Option<String>>>,
    logs: Arc<Mutex<Vec<String>>>,
) {
    thread::spawn(move || {
        let mut buf = BufReader::new(reader);
        let mut line = String::new();
        while buf.read_line(&mut line).unwrap_or(0) > 0 {
            let trimmed = line.trim();
            if let Some(url) = extract_cdp_url_from_line(trimmed) {
                let mut slot = discovered.lock().unwrap_or_else(|e| e.into_inner());
                if slot.is_none() {
                    *slot = Some(url);
                }
            }
            if !trimmed.is_empty() {
                let mut list = logs.lock().unwrap_or_else(|e| e.into_inner());
                if list.len() < 120 {
                    list.push(trimmed.to_owned());
                }
            }
            line.clear();
        }
    });
}

/// Extracts a `http://127.0.0.1:<port>` CDP endpoint URL from a FerroUI startup log line.
pub fn extract_cdp_url_from_line(line: &str) -> Option<String> {
    for prefix in ["FERROUI_CDP_URL=", "FerroUI CDP: "] {
        if let Some(idx) = line.find(prefix) {
            let rest = line[idx + prefix.len()..].trim();
            let token = rest.split_whitespace().next().unwrap_or("");
            if token.starts_with("http://") || token.starts_with("ws://") {
                return Some(token.trim_end_matches('/').to_owned());
            }
        }
    }
    None
}

fn parse_http_port(url: &str) -> Result<u16> {
    let stripped = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("ws://"))
        .unwrap_or(url);
    let host_port = stripped.split('/').next().unwrap_or(stripped);
    let port_str = host_port
        .rsplit_once(':')
        .map(|(_, p)| p)
        .ok_or_else(|| AutomationError::invalid_input(format!("missing port in URL '{url}'")))?;
    port_str
        .parse::<u16>()
        .map_err(|_| AutomationError::invalid_input(format!("invalid port in URL '{url}'")))
}

fn resolve_ferroui_page_ws(http_url: &str, timeout: Duration) -> Result<String> {
    let port = parse_http_port(http_url)?;
    let started = Instant::now();
    loop {
        if let Ok(body) = http_get_localhost(port, "/json/list") {
            if let Ok(Value::Array(targets)) = serde_json::from_str::<Value>(&body) {
                if let Some(ws) = targets
                    .iter()
                    .find_map(|t| t["webSocketDebuggerUrl"].as_str())
                {
                    return Ok(ws.to_owned());
                }
            }
        }
        if started.elapsed() >= timeout {
            return Err(AutomationError::timeout(format!(
                "FerroUI CDP endpoint at {http_url} did not advertise a page target within {timeout:?}"
            )));
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn wait_for_chrome_endpoints(port: u16, timeout: Duration) -> Result<(String, String, String)> {
    let started = Instant::now();
    loop {
        if let (Ok(ver_raw), Ok(list_raw)) = (
            http_get_localhost(port, "/json/version"),
            http_get_localhost(port, "/json/list"),
        ) {
            if let (Ok(ver), Ok(Value::Array(targets))) = (
                serde_json::from_str::<Value>(&ver_raw),
                serde_json::from_str::<Value>(&list_raw),
            ) {
                let browser_ws = ver["webSocketDebuggerUrl"].as_str().map(ToOwned::to_owned);
                let page_target = targets.iter().find(|t| t["type"].as_str() == Some("page"));
                if let (Some(b_ws), Some(pt)) = (browser_ws, page_target) {
                    if let (Some(p_ws), Some(id)) = (
                        pt["webSocketDebuggerUrl"].as_str(),
                        pt["id"].as_str(),
                    ) {
                        return Ok((b_ws, p_ws.to_owned(), id.to_owned()));
                    }
                }
            }
        }
        if started.elapsed() >= timeout {
            return Err(AutomationError::timeout(format!(
                "headless Chromium on 127.0.0.1:{port} did not expose CDP endpoints within {timeout:?}"
            )));
        }
        thread::sleep(Duration::from_millis(50));
    }
}

// =============================================================================
// Chromium Semantic DOM Projection Page & Runtime
// =============================================================================

const PROJECTION_PAGE_HTML: &str = r#"<!doctype html>
<html>
<head>
<meta charset="utf-8">
<title>FerroUI</title>
<style>
  html, body {
    margin: 0;
    padding: 0;
    width: 100%;
    height: 100%;
    overflow: hidden;
    background: transparent;
    font-family: system-ui, sans-serif;
  }
  #ferroui-root {
    position: fixed;
    left: 0;
    top: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
  }
  #ferroui-root * {
    box-sizing: border-box;
    margin: 0;
    padding: 0;
    border: 0;
    outline: none;
    background: transparent;
    color: transparent;
    appearance: none;
    -webkit-appearance: none;
  }
</style>
</head>
<body><div id="ferroui-root"></div></body>
</html>"#;

/// Incremental DOM projection runtime executing inside headless Chromium's V8.
///
/// Mirrors every `FerroUI.getSnapshot` node into canonical semantic HTML/WAI-ARIA elements at
/// exact `position: fixed` DIP geometry while recording DOM-initiated mutations (`fill`, `focus`,
/// `scrollIntoView`) into `window.__ferrouiPendingActions` for synchronous execution on FerroUI.
pub const PROJECTION_RUNTIME_JS: &str = r#"
(function() {
  if (typeof window.__ferrouiProject === 'function') return;
  window.__ferrouiPendingActions = [];
  window.__ferrouiSyncing = false;
  window.__ferrouiNodes = new Map();

  function classify(node) {
    const role = (node.role || '').toLowerCase();
    const ct = node.controlType || '';
    const isPassword = Boolean(node.isPassword) || ct.includes('Password');
    const multiline = Boolean(node.multiline);
    if (node.isDialog) return { tag: 'div', inputType: null, role: 'dialog', atomic: false, interactive: false };
    if (node.headingLevel && node.headingLevel >= 1) {
      const lvl = Math.min(6, Math.max(1, node.headingLevel));
      return { tag: 'h' + lvl, inputType: null, role: null, atomic: true, interactive: false };
    }
    if (ct === 'ToggleSwitch' || role === 'switch') {
      return { tag: 'button', inputType: null, role: 'switch', atomic: false, interactive: true };
    }
    switch (role) {
      case 'button': return { tag: 'button', inputType: null, role: null, atomic: false, interactive: true };
      case 'checkbox': return { tag: 'input', inputType: 'checkbox', role: null, atomic: true, interactive: true };
      case 'radio': return { tag: 'input', inputType: 'radio', role: null, atomic: true, interactive: true };
      case 'textbox':
        if (isPassword) return { tag: 'input', inputType: 'password', role: null, atomic: true, interactive: true };
        if (multiline) return { tag: 'textarea', inputType: null, role: null, atomic: true, interactive: true };
        return { tag: 'input', inputType: 'text', role: null, atomic: true, interactive: true };
      case 'slider': return { tag: 'input', inputType: 'range', role: null, atomic: true, interactive: true };
      case 'spinbutton': return { tag: 'input', inputType: 'number', role: null, atomic: true, interactive: true };
      case 'link': return { tag: 'a', inputType: null, role: null, atomic: false, interactive: true };
      case 'combobox': return { tag: 'div', inputType: null, role: 'combobox', atomic: false, interactive: true };
      case 'listbox': return { tag: 'div', inputType: null, role: 'listbox', atomic: false, interactive: false };
      case 'option': return { tag: 'div', inputType: null, role: 'option', atomic: false, interactive: true };
      case 'tab': return { tag: 'div', inputType: null, role: 'tab', atomic: false, interactive: true };
      case 'tablist': return { tag: 'div', inputType: null, role: 'tablist', atomic: false, interactive: false };
      case 'menu': return { tag: 'div', inputType: null, role: 'menu', atomic: false, interactive: false };
      case 'menubar': return { tag: 'div', inputType: null, role: 'menubar', atomic: false, interactive: false };
      case 'menuitem': return { tag: 'div', inputType: null, role: 'menuitem', atomic: false, interactive: true };
      case 'menuitemcheckbox': return { tag: 'div', inputType: null, role: 'menuitemcheckbox', atomic: false, interactive: true };
      case 'progressbar': return { tag: 'div', inputType: null, role: 'progressbar', atomic: true, interactive: false };
      case 'tree': return { tag: 'div', inputType: null, role: 'tree', atomic: false, interactive: false };
      case 'treeitem': return { tag: 'div', inputType: null, role: 'treeitem', atomic: false, interactive: true };
      case 'img': return { tag: 'div', inputType: null, role: 'img', atomic: true, interactive: false };
      case 'status': return { tag: 'div', inputType: null, role: 'status', atomic: false, interactive: false };
      case 'grid': return { tag: 'div', inputType: null, role: 'grid', atomic: false, interactive: false };
      case 'row': return { tag: 'div', inputType: null, role: 'row', atomic: false, interactive: true };
      case 'columnheader': return { tag: 'div', inputType: null, role: 'columnheader', atomic: false, interactive: true };
      case 'dialog': return { tag: 'div', inputType: null, role: 'dialog', atomic: false, interactive: false };
      default:
        if (ct === 'TextBlock' || (node.text && node.text.length > 0)) {
          return { tag: 'span', inputType: null, role: null, atomic: true, interactive: false };
        }
        return { tag: 'div', inputType: null, role: null, atomic: false, interactive: false };
    }
  }

  function setOrRemove(el, attr, val) {
    if (val === null || val === undefined || val === '') {
      if (el.hasAttribute(attr)) el.removeAttribute(attr);
    } else {
      const s = String(val);
      if (el.getAttribute(attr) !== s) el.setAttribute(attr, s);
    }
  }

  function queueAction(kind, el, extra) {
    if (window.__ferrouiSyncing) return;
    const rawId = el && el.dataset ? el.dataset.ferrouiNodeId : null;
    if (!rawId) return;
    const nodeId = Number(rawId);
    if (!Number.isFinite(nodeId)) return;
    window.__ferrouiPendingActions.push(Object.assign({ kind, nodeId }, extra || {}));
  }

  document.addEventListener('input', function(ev) {
    const el = ev.target;
    if (!el || !el.dataset || !el.dataset.ferrouiNodeId) return;
    if (el.tagName === 'INPUT' && (el.type === 'range' || el.type === 'number')) {
      queueAction('setRangeValue', el, { value: Number(el.value) });
    } else if (el.tagName === 'INPUT' && (el.type === 'text' || el.type === 'password')) {
      queueAction('setValue', el, { value: el.value });
    } else if (el.tagName === 'TEXTAREA') {
      queueAction('setValue', el, { value: el.value });
    }
  }, true);

  document.addEventListener('change', function(ev) {
    const el = ev.target;
    if (!el || !el.dataset || !el.dataset.ferrouiNodeId) return;
    if (el.tagName === 'INPUT' && (el.type === 'range' || el.type === 'number')) {
      queueAction('setRangeValue', el, { value: Number(el.value) });
    }
  }, true);

  document.addEventListener('focusin', function(ev) {
    queueAction('focus', ev.target, {});
  }, true);

  const origScrollIntoView = Element.prototype.scrollIntoView;
  Element.prototype.scrollIntoView = function() {
    queueAction('scrollIntoView', this, {});
    return origScrollIntoView.apply(this, arguments);
  };
  const origScrollIntoViewIfNeeded = Element.prototype.scrollIntoViewIfNeeded;
  Element.prototype.scrollIntoViewIfNeeded = function() {
    queueAction('scrollIntoView', this, {});
    if (typeof origScrollIntoViewIfNeeded === 'function') {
      return origScrollIntoViewIfNeeded.apply(this, arguments);
    }
    return origScrollIntoView.apply(this, arguments);
  };

  window.__ferrouiProject = function(snapshot) {
    window.__ferrouiSyncing = true;
    try {
      let root = document.getElementById('ferroui-root');
      if (!root) {
        root = document.createElement('div');
        root.id = 'ferroui-root';
        document.body.appendChild(root);
      }
      if (snapshot.title && document.title !== snapshot.title) {
        document.title = snapshot.title;
      }

      const nodes = snapshot.nodes || [];
      const byId = new Map();
      const specById = new Map();
      for (const n of nodes) {
        byId.set(n.nodeId, n);
        specById.set(n.nodeId, classify(n));
      }

      function hasInteractiveDescendant(nodeId) {
        const n = byId.get(nodeId);
        if (!n || !n.children) return false;
        for (const cid of n.children) {
          const cs = specById.get(cid);
          if (cs && cs.interactive) return true;
          if (hasInteractiveDescendant(cid)) return true;
        }
        return false;
      }

      function hasOptionOrListboxDescendant(nodeId) {
        const n = byId.get(nodeId);
        if (!n || !n.children) return false;
        for (const cid of n.children) {
          const cs = specById.get(cid);
          if (cs && (cs.role === 'option' || cs.role === 'listbox')) return true;
          if (hasOptionOrListboxDescendant(cid)) return true;
        }
        return false;
      }

      function collectDescendantText(nodeId) {
        const n = byId.get(nodeId);
        if (!n) return '';
        if (n.text && n.text.length > 0) return n.text;
        let out = [];
        for (const cid of (n.children || [])) {
          const sub = collectDescendantText(cid);
          if (sub) out.push(sub);
        }
        return out.join(' ').trim();
      }

      // Skip internal template descendants of atomic controls (<input>, <textarea>, headings,
      // progressbar, TextBlock) and leaf interactive controls (<button>, <tab>, <option>, <switch>,
      // <combobox> without inline options) so getByText().click() / getByRole().click()
      // hit the semantic element directly with zero wrapper occlusion.
      const skipped = new Set();
      const flattenedInteractive = new Set();
      function markSkippedDescendants(nodeId) {
        const n = byId.get(nodeId);
        if (!n || !n.children) return;
        for (const cid of n.children) {
          skipped.add(cid);
          markSkippedDescendants(cid);
        }
      }
      for (const n of nodes) {
        if (skipped.has(n.nodeId)) continue;
        const spec = specById.get(n.nodeId);
        if (spec.atomic) {
          markSkippedDescendants(n.nodeId);
        } else if (spec.role === 'combobox' && !hasOptionOrListboxDescendant(n.nodeId)) {
          flattenedInteractive.add(n.nodeId);
          markSkippedDescendants(n.nodeId);
        } else if (spec.interactive && spec.role !== 'combobox' && !hasInteractiveDescendant(n.nodeId)) {
          flattenedInteractive.add(n.nodeId);
          markSkippedDescendants(n.nodeId);
        }
      }

      const liveIds = new Set();
      const domMap = window.__ferrouiNodes;

      for (const n of nodes) {
        if (skipped.has(n.nodeId)) continue;
        liveIds.add(n.nodeId);
        const spec = specById.get(n.nodeId);
        let el = domMap.get(n.nodeId);
        const wantedTag = spec.tag.toUpperCase();
        if (!el || el.tagName !== wantedTag || (spec.inputType && el.type !== spec.inputType)) {
          const next = document.createElement(spec.tag);
          if (spec.tag === 'button') next.type = 'button';
          if (spec.tag === 'a') next.href = '#';
          if (spec.inputType) next.type = spec.inputType;
          if (el && el.parentNode) el.parentNode.replaceChild(next, el);
          el = next;
          domMap.set(n.nodeId, el);
        }

        el.dataset.ferrouiNodeId = String(n.nodeId);
        el.dataset.ferrouiType = n.controlType || '';
        setOrRemove(el, 'data-testid', n.testId || null);
        if (n.testId) {
          if (el.id !== n.testId) el.id = n.testId;
        } else if (el.id) {
          el.removeAttribute('id');
        }
        setOrRemove(el, 'role', spec.role);
        setOrRemove(el, 'aria-label', n.accessibleName || null);
        setOrRemove(el, 'aria-description', n.description || null);
        setOrRemove(el, 'aria-checked', n.checked || null);
        setOrRemove(el, 'aria-pressed', n.pressed || null);
        setOrRemove(el, 'aria-expanded', n.expanded === true ? 'true' : (n.expanded === false ? 'false' : null));
        setOrRemove(el, 'aria-selected', n.selected === true ? 'true' : (n.selected === false ? 'false' : null));
        setOrRemove(el, 'aria-disabled', n.enabled === false ? 'true' : null);
        setOrRemove(el, 'aria-readonly', n.readOnly === true ? 'true' : null);
        if (n.rangeMin !== null && n.rangeMin !== undefined) setOrRemove(el, 'aria-valuemin', n.rangeMin);
        if (n.rangeMax !== null && n.rangeMax !== undefined) setOrRemove(el, 'aria-valuemax', n.rangeMax);
        if (n.rangeValue !== null && n.rangeValue !== undefined) setOrRemove(el, 'aria-valuenow', n.rangeValue);

        if (spec.tag === 'input' || spec.tag === 'textarea' || spec.tag === 'button') {
          el.disabled = n.enabled === false;
        }
        if (spec.tag === 'input' && (spec.inputType === 'checkbox' || spec.inputType === 'radio')) {
          el.checked = n.checked === 'true' || n.selected === true;
          el.indeterminate = n.checked === 'mixed';
        } else if (spec.tag === 'input' && (spec.inputType === 'range' || spec.inputType === 'number')) {
          if (n.rangeMin !== null && n.rangeMin !== undefined) el.min = String(n.rangeMin);
          if (n.rangeMax !== null && n.rangeMax !== undefined) el.max = String(n.rangeMax);
          if (n.rangeValue !== null && n.rangeValue !== undefined) el.value = String(n.rangeValue);
        } else if (spec.tag === 'input' || spec.tag === 'textarea') {
          const val = n.value !== null && n.value !== undefined ? String(n.value) : (n.text || '');
          if (el.value !== val) el.value = val;
          el.readOnly = Boolean(n.readOnly);
          if (n.placeholder) el.placeholder = n.placeholder;
          else if (el.placeholder) el.removeAttribute('placeholder');
        } else if (spec.atomic || flattenedInteractive.has(n.nodeId)) {
          const txt = (n.text !== null && n.text !== undefined && n.text !== '')
            ? n.text
            : (n.accessibleName || collectDescendantText(n.nodeId) || '');
          if (el.textContent !== txt) el.textContent = txt;
        } else if (spec.interactive && (!n.children || n.children.length === 0)) {
          const txt = n.accessibleName || n.text || '';
          if (el.textContent !== txt) el.textContent = txt;
        }

        if (n.focusable && el.tabIndex < 0 && spec.tag === 'div') {
          el.tabIndex = 0;
        }

        const b = n.bounds || { x: 0, y: 0, width: 0, height: 0 };
        const st = el.style;
        const leftPx = b.x + 'px';
        const topPx = b.y + 'px';
        const widthPx = Math.max(0, b.width) + 'px';
        const heightPx = Math.max(0, b.height) + 'px';
        const displayVal = (n.visible === false) ? 'none' : 'block';
        const opacityVal = String(n.opacity !== undefined ? n.opacity : 1);
        const zIndexVal = String((n.zIndex || 0) + (spec.interactive ? 10 : 0));
        const pointerVal = (spec.interactive && n.visible !== false) ? 'auto' : 'none';
        if (st.position !== 'fixed') st.position = 'fixed';
        if (st.left !== leftPx) st.left = leftPx;
        if (st.top !== topPx) st.top = topPx;
        if (st.width !== widthPx) st.width = widthPx;
        if (st.height !== heightPx) st.height = heightPx;
        if (st.display !== displayVal) st.display = displayVal;
        if (st.opacity !== opacityVal) st.opacity = opacityVal;
        if (st.zIndex !== zIndexVal) st.zIndex = zIndexVal;
        if (st.pointerEvents !== pointerVal) st.pointerEvents = pointerVal;
      }

      // Remove detached nodes.
      for (const [id, el] of Array.from(domMap.entries())) {
        if (!liveIds.has(id)) {
          if (el.parentNode) el.parentNode.removeChild(el);
          domMap.delete(id);
        }
      }

      // Reconcile parent-child hierarchy in pre-order.
      for (const n of nodes) {
        if (!liveIds.has(n.nodeId)) continue;
        const el = domMap.get(n.nodeId);
        const parentEl = (n.parentId && liveIds.has(n.parentId)) ? domMap.get(n.parentId) : root;
        if (parentEl && el && el.parentNode !== parentEl) {
          parentEl.appendChild(el);
        }
      }

      // Sync keyboard focus without triggering a feedback action.
      if (snapshot.focusedNodeId && domMap.has(snapshot.focusedNodeId)) {
        const focusEl = domMap.get(snapshot.focusedNodeId);
        if (document.activeElement !== focusEl && typeof focusEl.focus === 'function') {
          focusEl.focus({ preventScroll: true });
        }
      }
      return liveIds.size;
    } finally {
      window.__ferrouiSyncing = false;
    }
  };
})();
"#;
