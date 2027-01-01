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

use crate::driver::{
    create_secure_temp_dir, find_chrome_executable, http_get_localhost, pick_free_port,
    LaunchConfig,
};
use crate::error::{AutomationError, Result};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command as ProcessCommand, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tungstenite::protocol::WebSocketConfig;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

const MAX_BRIDGE_WS_BYTES: usize = 32 * 1024 * 1024;
const MAX_BRIDGE_HEADER_BYTES: usize = 64 * 1024;
const MAX_BRIDGE_CLIENTS: usize = 32;
const MAX_PENDING_BINDING_ACTIONS: usize = 256;
const MAX_POST_EVAL_IDS: usize = 1024;
static NEXT_BRIDGE_CONN_ID: AtomicU64 = AtomicU64::new(1);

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
        | "Page.reload"
        | "Page.getNavigationHistory"
        | "Page.navigateToHistoryEntry" => CdpRoute::FerroUiOnly,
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

    if let Some(level) = heading_level.filter(|&l| l >= 1) {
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
        "tabpanel" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("tabpanel"),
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
        "menuitemradio" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("menuitemradio"),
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
        "alert" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("alert"),
            is_atomic: false,
            is_interactive: false,
        },
        "alertdialog" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("alertdialog"),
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
        "table" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("table"),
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
        "rowgroup" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("rowgroup"),
            is_atomic: false,
            is_interactive: false,
        },
        "cell" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("cell"),
            is_atomic: false,
            is_interactive: true,
        },
        "gridcell" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("gridcell"),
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
        "toolbar" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("toolbar"),
            is_atomic: false,
            is_interactive: false,
        },
        "tooltip" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("tooltip"),
            is_atomic: false,
            is_interactive: false,
        },
        "separator" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("separator"),
            is_atomic: true,
            is_interactive: false,
        },
        "group" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("group"),
            is_atomic: false,
            is_interactive: false,
        },
        "region" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("region"),
            is_atomic: false,
            is_interactive: false,
        },
        "scrollbar" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("scrollbar"),
            is_atomic: false,
            is_interactive: true,
        },
        "navigation" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("navigation"),
            is_atomic: false,
            is_interactive: false,
        },
        "main" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("main"),
            is_atomic: false,
            is_interactive: false,
        },
        "banner" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("banner"),
            is_atomic: false,
            is_interactive: false,
        },
        "complementary" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("complementary"),
            is_atomic: false,
            is_interactive: false,
        },
        "contentinfo" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("contentinfo"),
            is_atomic: false,
            is_interactive: false,
        },
        "form" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("form"),
            is_atomic: false,
            is_interactive: false,
        },
        "search" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("search"),
            is_atomic: false,
            is_interactive: false,
        },
        "document" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("document"),
            is_atomic: false,
            is_interactive: false,
        },
        "heading" => ProjectedElement {
            tag: "h2",
            input_type: None,
            explicit_role: None,
            is_atomic: true,
            is_interactive: false,
        },
        "list" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("list"),
            is_atomic: false,
            is_interactive: false,
        },
        "listitem" => ProjectedElement {
            tag: "div",
            input_type: None,
            explicit_role: Some("listitem"),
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

#[cfg(windows)]
struct WindowsChildJob(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
unsafe impl Send for WindowsChildJob {}
#[cfg(windows)]
unsafe impl Sync for WindowsChildJob {}

#[cfg(windows)]
impl WindowsChildJob {
    fn new() -> Option<Self> {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::JobObjects::{
            CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        };
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return None;
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const _,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if ok == 0 {
                CloseHandle(job);
                return None;
            }
            Some(Self(job))
        }
    }

    fn assign(&self, child: &Child) -> bool {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;
        unsafe { AssignProcessToJobObject(self.0, child.as_raw_handle() as _) != 0 }
    }
}

#[cfg(windows)]
impl Drop for WindowsChildJob {
    fn drop(&mut self) {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::JobObjects::TerminateJobObject;
        if !self.0.is_null() {
            unsafe {
                let _ = TerminateJobObject(self.0, 1);
                CloseHandle(self.0);
            }
            self.0 = std::ptr::null_mut();
        }
    }
}

fn kill_child_tree(child: &mut Child) {
    #[cfg(unix)]
    {
        let pid = child.id() as libc::pid_t;
        if pid > 0 {
            unsafe {
                libc::kill(-pid, libc::SIGKILL);
            }
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let pid = child.id();
        if pid > 0 {
            let _ = ProcessCommand::new("taskkill")
                .args(["/PID", &pid.to_string(), "/T", "/F"])
                .creation_flags(CREATE_NO_WINDOW)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn remove_dir_with_retries(dir: &PathBuf) {
    for attempt in 0..50 {
        match std::fs::remove_dir_all(dir) {
            Ok(()) => return,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return,
            Err(_) if attempt < 49 => thread::sleep(Duration::from_millis(100)),
            Err(_) => return,
        }
    }
}

struct BridgeChildGuard(Option<Child>);

impl BridgeChildGuard {
    fn new(child: Child) -> Self {
        Self(Some(child))
    }

    fn as_mut(&mut self) -> Option<&mut Child> {
        self.0.as_mut()
    }

    fn disarm(&mut self) -> Option<Child> {
        self.0.take()
    }
}

impl Drop for BridgeChildGuard {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            kill_child_tree(&mut child);
        }
    }
}

struct BridgeTempDirGuard(Option<PathBuf>);

impl BridgeTempDirGuard {
    fn new(path: PathBuf) -> Self {
        Self(Some(path))
    }

    fn disarm(&mut self) -> Option<PathBuf> {
        self.0.take()
    }
}

impl Drop for BridgeTempDirGuard {
    fn drop(&mut self) {
        if let Some(dir) = self.0.take() {
            remove_dir_with_retries(&dir);
        }
    }
}

fn connect_ws_configured(
    url: &str,
    read_timeout: Option<Duration>,
    write_timeout: Option<Duration>,
) -> Result<WebSocket<MaybeTlsStream<TcpStream>>> {
    let ws_cfg = WebSocketConfig::default()
        .max_message_size(Some(MAX_BRIDGE_WS_BYTES))
        .max_frame_size(Some(MAX_BRIDGE_WS_BYTES));
    if let Some(rest) = url.strip_prefix("ws://") {
        let host_port = rest.split('/').next().unwrap_or("");
        if let Ok(addr) = host_port.parse::<SocketAddr>() {
            let connect_to = read_timeout
                .or(write_timeout)
                .unwrap_or(Duration::from_secs(5));
            let tcp = TcpStream::connect_timeout(&addr, connect_to).map_err(|e| {
                AutomationError::transport(format!("failed to connect WebSocket at {url}: {e}"))
            })?;
            let _ = tcp.set_nodelay(true);
            let _ = tcp.set_read_timeout(read_timeout);
            let _ = tcp.set_write_timeout(write_timeout);
            let (ws, _) = tungstenite::client::client_with_config(
                url,
                MaybeTlsStream::Plain(tcp),
                Some(ws_cfg),
            )
            .map_err(|e| {
                AutomationError::transport(format!("failed to handshake WebSocket at {url}: {e}"))
            })?;
            return Ok(ws);
        }
    }
    let (ws, _) = tungstenite::client::connect_with_config(url, Some(ws_cfg), 3).map_err(|e| {
        AutomationError::transport(format!("failed to connect WebSocket at {url}: {e}"))
    })?;
    if let MaybeTlsStream::Plain(tcp) = ws.get_ref() {
        let _ = tcp.set_nodelay(true);
        let _ = tcp.set_read_timeout(read_timeout);
        let _ = tcp.set_write_timeout(write_timeout);
    }
    Ok(ws)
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
    chrome_browser_ws: String,
    stop: Arc<AtomicBool>,
    accept_handle: Mutex<Option<thread::JoinHandle<()>>>,
    conn_handles: Arc<Mutex<Vec<thread::JoinHandle<()>>>>,
    active_sockets: Arc<Mutex<HashMap<u64, TcpStream>>>,
    chrome_child: Option<Child>,
    app_child: Option<Child>,
    #[cfg(windows)]
    _child_job: Option<WindowsChildJob>,
    user_data_dir: Option<PathBuf>,
}

impl CdpBridgeServer {
    /// Starts the Semantic CDP Projection Bridge (launches FerroUI if configured, launches
    /// headless Chromium, projects the live FerroUI UI tree, and serves CDP HTTP + WebSocket).
    pub fn start(config: CdpBridgeConfig) -> Result<Self> {
        #[cfg(windows)]
        let child_job = WindowsChildJob::new();
        let mut app_guard: Option<BridgeChildGuard> = None;
        let (ferro_http_url, ferro_ws_url) = if let Some(launch) = config.launch {
            let (http_url, child) = launch_ferroui_with_cdp(launch, config.startup_timeout)?;
            #[cfg(windows)]
            if let Some(ref job) = child_job {
                let _ = job.assign(&child);
            }
            let mut guard = BridgeChildGuard::new(child);
            let ws_url =
                resolve_ferroui_page_ws(&http_url, config.startup_timeout, guard.as_mut())?;
            app_guard = Some(guard);
            (http_url, ws_url)
        } else if let Some(url) = config.cdp_url {
            let ws_url = if url.starts_with("ws://") || url.starts_with("wss://") {
                url.clone()
            } else {
                resolve_ferroui_page_ws(&url, config.startup_timeout, None)?
            };
            (url, ws_url)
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
                    "Chrome/Chromium executable not found; install Chrome or set FERROUI_CHROME / CHROME_PATH / CHROME",
                )
            })?;

        let ferro_ws = connect_ws_configured(
            &ferro_ws_url,
            Some(Duration::from_secs(30)),
            Some(Duration::from_secs(30)),
        )?;
        // Enable FerroUI Log stream so app logs project to browser console.
        let mut ferro_client = SimpleCdpClient::new(ferro_ws, true);
        let _ = ferro_client.call("Log.enable", json!({}));
        let initial_snapshot = ferro_client
            .call("FerroUI.getSnapshot", json!({}))
            .unwrap_or_else(|_| json!({ "width": 1024, "height": 768, "scale": 1.0, "nodes": [] }));
        let init_w = initial_snapshot
            .get("width")
            .and_then(Value::as_f64)
            .filter(|&v| v.is_finite() && v >= 1.0)
            .map(|v| v.round() as u32)
            .unwrap_or(1024);
        let init_h = initial_snapshot
            .get("height")
            .and_then(Value::as_f64)
            .filter(|&v| v.is_finite() && v >= 1.0)
            .map(|v| v.round() as u32)
            .unwrap_or(768);
        let init_scale = initial_snapshot
            .get("scale")
            .and_then(Value::as_f64)
            .filter(|s| s.is_finite() && (0.5..=4.0).contains(s))
            .unwrap_or(1.0);

        let chrome_port = pick_free_port()?;
        let user_data_dir = create_secure_temp_dir("ferroui-cdp-bridge")?;
        let mut dir_guard = BridgeTempDirGuard::new(user_data_dir);

        let mut chrome_cmd = ProcessCommand::new(&chrome_exe);
        chrome_cmd
            .args([
                "--headless=new",
                &format!("--remote-debugging-port={chrome_port}"),
                &format!("--user-data-dir={}", dir_guard.0.as_ref().unwrap().display()),
                &format!("--window-size={init_w},{init_h}"),
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-background-networking",
                "--disable-background-timer-throttling",
                "--disable-renderer-backgrounding",
                "--disable-backgrounding-occluded-windows",
                "--disable-breakpad",
                "--disable-crash-reporter",
                "--disable-component-update",
                "--disable-default-apps",
                "--disable-extensions",
                "--disable-gpu",
                "--disable-gpu-shader-disk-cache",
                "--disable-sync",
                "--metrics-recording-only",
                "--no-pings",
                "--disk-cache-size=1",
                "about:blank",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(target_os = "linux")]
        {
            chrome_cmd.arg("--no-sandbox");
            chrome_cmd.arg("--disable-dev-shm-usage");
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            chrome_cmd.process_group(0);
        }
        let chrome_child = chrome_cmd.spawn().map_err(|e| {
            AutomationError::transport(format!(
                "failed to launch headless Chromium ({}): {e}",
                chrome_exe.display()
            ))
        })?;
        #[cfg(windows)]
        if let Some(ref job) = child_job {
            let _ = job.assign(&chrome_child);
        }
        let mut chrome_guard = BridgeChildGuard::new(chrome_child);

        let (chrome_browser_ws, chrome_page_ws, main_frame_id) =
            wait_for_chrome_endpoints(chrome_port, config.startup_timeout, chrome_guard.as_mut())?;

        let ctrl_ws_raw = connect_ws_configured(
            &chrome_page_ws,
            Some(Duration::from_secs(30)),
            Some(Duration::from_secs(30)),
        )?;
        let mut ctrl = SimpleCdpClient::new(ctrl_ws_raw, false);
        let _ = ctrl.call("Page.enable", json!({}));
        let _ = ctrl.call("Runtime.enable", json!({}));
        let _ = ctrl.call(
            "Emulation.setDeviceMetricsOverride",
            json!({
                "width": init_w,
                "height": init_h,
                "deviceScaleFactor": init_scale,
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
        let _ = ctrl.call("Page.bringToFront", json!({}));
        let _ = ctrl.call(
            "Runtime.evaluate",
            json!({ "expression": PROJECTION_RUNTIME_JS }),
        );

        let mut backend = BridgeBackend {
            ferro: ferro_client,
            ctrl,
            chrome_browser_ws: chrome_browser_ws.clone(),
            chrome_page_ws,
            main_frame_id,
            dirty: true,
            sync_interval: config.sync_interval.max(Duration::from_millis(10)),
            last_sync: None,
            last_viewport: (init_w, init_h, (init_scale * 100.0).round() as u32),
            client_emulation_override: false,
            last_nodes: HashMap::new(),
            last_order: Vec::new(),
            last_meta_sig: String::new(),
            last_title: String::new(),
            current_url: "ferroui://app".to_owned(),
            next_nav_seq: 1,
            password_node_ids: HashSet::new(),
            focused_is_password: false,
            focus_sync_needed: false,
            last_executed_action_epoch: String::new(),
            last_executed_action_seq: 0,
        };
        let _ = backend.sync_from_ferroui(true);

        let listener = TcpListener::bind(SocketAddr::new(
            IpAddr::V4(Ipv4Addr::LOCALHOST),
            config.listen_port,
        ))?;
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?;
        let stop = Arc::new(AtomicBool::new(false));
        let conn_handles: Arc<Mutex<Vec<thread::JoinHandle<()>>>> =
            Arc::new(Mutex::new(Vec::new()));
        let active_sockets: Arc<Mutex<HashMap<u64, TcpStream>>> =
            Arc::new(Mutex::new(HashMap::new()));

        let shared = Arc::new(Mutex::new(backend));
        let stop_bg = stop.clone();
        let shared_bg = shared.clone();
        let conns_bg = conn_handles.clone();
        let sockets_bg = active_sockets.clone();
        let accept_handle = thread::Builder::new()
            .name("FerroUI CDP Bridge".to_owned())
            .spawn(move || {
                while !stop_bg.load(Ordering::Acquire) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let conn_id = NEXT_BRIDGE_CONN_ID.fetch_add(1, Ordering::Relaxed);
                            let allowed = if let Ok(mut sock_guard) = sockets_bg.lock() {
                                if sock_guard.len() >= MAX_BRIDGE_CLIENTS
                                    || stop_bg.load(Ordering::Acquire)
                                {
                                    false
                                } else if let Ok(cloned) = stream.try_clone() {
                                    sock_guard.insert(conn_id, cloned);
                                    true
                                } else {
                                    false
                                }
                            } else {
                                false
                            };
                            if !allowed {
                                let _ = stream.shutdown(Shutdown::Both);
                                continue;
                            }
                            let st = shared_bg.clone();
                            let conn_stop = stop_bg.clone();
                            let conn_sockets = sockets_bg.clone();
                            if let Ok(handle) = thread::Builder::new()
                                .name("FerroUI CDP Bridge Conn".to_owned())
                                .spawn(move || {
                                    struct ActiveSocketGuard {
                                        id: u64,
                                        map: Arc<Mutex<HashMap<u64, TcpStream>>>,
                                    }
                                    impl Drop for ActiveSocketGuard {
                                        fn drop(&mut self) {
                                            if let Ok(mut g) = self.map.lock() {
                                                g.remove(&self.id);
                                            }
                                        }
                                    }
                                    let _sock_guard = ActiveSocketGuard {
                                        id: conn_id,
                                        map: conn_sockets,
                                    };
                                    serve_bridge_conn(stream, addr, chrome_port, st, conn_stop)
                                })
                            {
                                if let Ok(mut guard) = conns_bg.lock() {
                                    guard.retain(|h| !h.is_finished());
                                    guard.push(handle);
                                }
                            } else if let Ok(mut sock_guard) = sockets_bg.lock() {
                                sock_guard.remove(&conn_id);
                            }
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
            chrome_browser_ws,
            stop,
            accept_handle: Mutex::new(Some(accept_handle)),
            conn_handles,
            active_sockets,
            chrome_child: chrome_guard.disarm(),
            app_child: app_guard.and_then(|mut g| g.disarm()),
            #[cfg(windows)]
            _child_job: child_job,
            user_data_dir: dir_guard.disarm(),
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

    /// Stops accepting new CDP clients and joins the accept and client connection threads.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Release);
        if let Ok(mut guard) = self.accept_handle.lock() {
            if let Some(handle) = guard.take() {
                let _ = handle.join();
            }
        }
        if let Ok(mut socks) = self.active_sockets.lock() {
            for (_, sock) in socks.drain() {
                let _ = sock.shutdown(Shutdown::Both);
            }
        }
        let handles: Vec<thread::JoinHandle<()>> = self
            .conn_handles
            .lock()
            .ok()
            .map(|mut guard| guard.drain(..).collect())
            .unwrap_or_default();
        for handle in handles {
            let _ = handle.join();
        }
    }
}

impl Drop for CdpBridgeServer {
    fn drop(&mut self) {
        self.stop();
        #[cfg(windows)]
        let had_job = self._child_job.is_some();
        #[cfg(not(windows))]
        let had_job = false;

        let mut chrome_child = self.chrome_child.take();
        if !had_job {
            if let Some(ref mut child) = chrome_child {
                // Attempt a graceful `Browser.close` so Chromium flushes and releases profile locks.
                if let Ok(mut ws) = connect_ws_configured(
                    &self.chrome_browser_ws,
                    Some(Duration::from_millis(200)),
                    Some(Duration::from_millis(200)),
                ) {
                    let _ = ws.send(Message::Text(
                        json!({ "id": 1, "method": "Browser.close", "params": {} })
                            .to_string()
                            .into(),
                    ));
                    let _ = ws.close(None);
                }
                let deadline = Instant::now() + Duration::from_millis(250);
                while Instant::now() < deadline {
                    if let Ok(Some(_)) = child.try_wait() {
                        chrome_child = None;
                        break;
                    }
                    thread::sleep(Duration::from_millis(20));
                }
            }
        }
        // On Windows, closing the Job Object (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`) terminates
        // both Chromium (with all GPU/renderer/crashpad helpers) and the launched app instantly
        // in the kernel, avoiding slow `taskkill.exe` invocations that block shutdown.
        #[cfg(windows)]
        {
            let _ = self._child_job.take();
        }
        if let Some(mut child) = chrome_child {
            if had_job {
                let _ = child.kill();
                let _ = child.wait();
            } else {
                kill_child_tree(&mut child);
            }
        }
        if let Some(mut app) = self.app_child.take() {
            if had_job {
                let _ = app.kill();
                let _ = app.wait();
            } else {
                kill_child_tree(&mut app);
            }
        }
        if let Some(dir) = self.user_data_dir.take() {
            remove_dir_with_retries(&dir);
        }
    }
}

// =============================================================================
// Backend State & Synchronous Two-Way Projection Engine
// =============================================================================

struct SimpleCdpClient {
    ws: WebSocket<MaybeTlsStream<TcpStream>>,
    next_id: u64,
    capture_events: bool,
    queued_events: Vec<Value>,
}

impl SimpleCdpClient {
    fn new(ws: WebSocket<MaybeTlsStream<TcpStream>>, capture_events: bool) -> Self {
        Self {
            ws,
            next_id: 1,
            capture_events,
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
                    if self.capture_events
                        && val.get("method").is_some()
                        && self.queued_events.len() < 256
                    {
                        self.queued_events.push(val);
                    }
                }
                Message::Ping(_) => {
                    // tungstenite automatically queues Pong on Ping; flush without sending a duplicate.
                    let _ = self.ws.flush();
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
    chrome_browser_ws: String,
    chrome_page_ws: String,
    main_frame_id: String,
    dirty: bool,
    sync_interval: Duration,
    last_sync: Option<Instant>,
    last_viewport: (u32, u32, u32),
    client_emulation_override: bool,
    last_nodes: HashMap<u64, String>,
    last_order: Vec<u64>,
    last_meta_sig: String,
    last_title: String,
    current_url: String,
    next_nav_seq: u64,
    password_node_ids: HashSet<u64>,
    focused_is_password: bool,
    focus_sync_needed: bool,
    last_executed_action_epoch: String,
    last_executed_action_seq: u64,
}

impl BridgeBackend {
    fn sync_from_ferroui(&mut self, force: bool) -> Result<()> {
        if !force
            && !self.dirty
            && self
                .last_sync
                .is_some_and(|t| t.elapsed() < self.sync_interval)
        {
            return Ok(());
        }
        let mut snapshot = self.ferro.call("FerroUI.getSnapshot", json!({}))?;
        if let Some(obj) = snapshot.as_object_mut() {
            // `revision` increments on every snapshot call; ignore it for change detection
            // so idle polls never trigger redundant V8 projections or Blink style recalcs.
            obj.remove("revision");
        }
        if let Some(title) = snapshot.get("title").and_then(Value::as_str) {
            self.last_title = title.to_owned();
        }

        // Bidirectional viewport & DPR sync: when FerroUI finishes initial layout or resizes
        // natively, keep headless Chromium's layout viewport & deviceScaleFactor aligned unless
        // the client explicitly installed `Emulation.setDeviceMetricsOverride`.
        if !self.client_emulation_override {
            let snap_w = snapshot
                .get("width")
                .and_then(Value::as_f64)
                .filter(|&v| v.is_finite() && v >= 1.0)
                .map(|v| v.round() as u32);
            let snap_h = snapshot
                .get("height")
                .and_then(Value::as_f64)
                .filter(|&v| v.is_finite() && v >= 1.0)
                .map(|v| v.round() as u32);
            let snap_scale = snapshot
                .get("scale")
                .and_then(Value::as_f64)
                .filter(|s| s.is_finite() && (0.5..=4.0).contains(s))
                .unwrap_or(1.0);
            if let (Some(w), Some(h)) = (snap_w, snap_h) {
                let vp_key = (w, h, (snap_scale * 100.0).round() as u32);
                if vp_key != self.last_viewport {
                    let _ = self.ctrl.call(
                        "Emulation.setDeviceMetricsOverride",
                        json!({
                            "width": w,
                            "height": h,
                            "deviceScaleFactor": snap_scale,
                            "mobile": false
                        }),
                    );
                    self.last_viewport = vp_key;
                }
            }
        }

        let focused_node_id = snapshot.get("focusedNodeId").cloned().unwrap_or(Value::Null);
        let meta_sig = format!("{}\x1f{}", self.last_title, focused_node_id);

        let nodes_arr = snapshot
            .get("nodes")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        let mut next_nodes: HashMap<u64, String> = HashMap::with_capacity(nodes_arr.len());
        let mut next_order: Vec<u64> = Vec::with_capacity(nodes_arr.len());
        let mut upsert_nodes: Vec<Value> = Vec::new();
        self.password_node_ids.clear();
        for node in &nodes_arr {
            let Some(nid) = node.get("nodeId").and_then(Value::as_u64) else {
                continue;
            };
            if node.get("isPassword").and_then(Value::as_bool) == Some(true) {
                self.password_node_ids.insert(nid);
            }
            let encoded = serde_json::to_string(node)?;
            next_order.push(nid);
            let changed = self.last_nodes.get(&nid).map(String::as_str) != Some(encoded.as_str());
            if changed {
                upsert_nodes.push(node.clone());
            }
            next_nodes.insert(nid, encoded);
        }
        self.focused_is_password = focused_node_id
            .as_u64()
            .is_some_and(|id| self.password_node_ids.contains(&id));
        let removed_ids: Vec<u64> = self
            .last_nodes
            .keys()
            .copied()
            .filter(|id| !next_nodes.contains_key(id))
            .collect();
        let order_changed = next_order != self.last_order;
        let meta_changed = meta_sig != self.last_meta_sig;
        let any_changed =
            !upsert_nodes.is_empty() || !removed_ids.is_empty() || order_changed || meta_changed;

        let mut projected_ok = true;
        if force || any_changed {
            let use_delta = !force
                && !self.last_nodes.is_empty()
                && upsert_nodes.len().saturating_mul(3) < nodes_arr.len().max(1);
            let call_js = if use_delta {
                let delta_json = serde_json::to_string(&json!({
                    "title": self.last_title,
                    "focusedNodeId": focused_node_id,
                    "order": next_order,
                    "upsert": upsert_nodes,
                    "remove": removed_ids,
                }))?;
                format!(
                    "(typeof window.__ferrouiApplyDelta==='function' ? (window.__ferrouiApplyDelta({delta_json}) !== false) : false)"
                )
            } else {
                let snap_json = serde_json::to_string(&snapshot)?;
                format!(
                    "(typeof window.__ferrouiProject==='function' ? (window.__ferrouiProject({snap_json}) !== false) : false)"
                )
            };
            let ok = self
                .ctrl
                .call(
                    "Runtime.evaluate",
                    json!({ "expression": call_js, "returnByValue": true }),
                )
                .ok()
                .is_some_and(|v| {
                    v.get("exceptionDetails").is_none()
                        && v.get("result")
                            .and_then(|r| r.get("value"))
                            .and_then(Value::as_bool)
                            == Some(true)
                });
            if !ok {
                // Page navigated or reloaded without our runtime installed yet (or delta cache
                // was invalidated): install runtime if needed and project full snapshot.
                let _ = self.ctrl.call(
                    "Runtime.evaluate",
                    json!({ "expression": PROJECTION_RUNTIME_JS }),
                );
                let snap_json = serde_json::to_string(&snapshot)?;
                let full_js = format!(
                    "(typeof window.__ferrouiProject==='function' ? (window.__ferrouiProject({snap_json}) !== false) : false)"
                );
                projected_ok = self
                    .ctrl
                    .call(
                        "Runtime.evaluate",
                        json!({ "expression": full_js, "returnByValue": true }),
                    )
                    .ok()
                    .is_some_and(|v| {
                        v.get("exceptionDetails").is_none()
                            && v.get("result")
                                .and_then(|r| r.get("value"))
                                .and_then(Value::as_bool)
                                == Some(true)
                    });
            }
            if projected_ok {
                self.last_nodes = next_nodes;
                self.last_order = next_order;
                self.last_meta_sig = meta_sig;
            }
        }

        // Batch FerroUI framework logs into a SINGLE Runtime.evaluate so Playwright/Puppeteer
        // `page.on("console", ...)` listeners receive real FerroUI logs with minimal overhead.
        let mut log_batch: Vec<(&'static str, String)> = Vec::new();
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
                    log_batch.push((console_fn, text.to_owned()));
                }
            }
        }
        if !log_batch.is_empty() {
            let batch_json = serde_json::to_string(&log_batch)?;
            let js = format!(
                "(function(xs){{for(const [f,t] of xs){{console[f](t);}}}})({batch_json})"
            );
            let _ = self.ctrl.call("Runtime.evaluate", json!({ "expression": js }));
        }

        if projected_ok {
            self.dirty = false;
            self.focus_sync_needed = false;
            self.last_sync = Some(Instant::now());
        } else {
            self.dirty = true;
        }
        Ok(())
    }

    /// Executes a batch of DOM-initiated actions (`setValue`, `setRangeValue`, `focus`,
    /// `selectAll`, `scrollIntoView`, `click`/`invoke`) synchronously on FerroUI and marks the
    /// projection dirty. Actions carry a monotonic `(epoch, seq)` pair so dual push/drain paths
    /// execute each action at most once.
    fn execute_dom_actions(&mut self, actions: &[Value]) -> bool {
        if actions.is_empty() {
            return false;
        }
        let mut executed = false;
        for act in actions {
            if let Some(seq) = act.get("seq").and_then(Value::as_u64) {
                let epoch = act.get("epoch").and_then(Value::as_str).unwrap_or("");
                if !epoch.is_empty() && epoch != self.last_executed_action_epoch {
                    self.last_executed_action_epoch = epoch.to_owned();
                    self.last_executed_action_seq = 0;
                }
                if seq <= self.last_executed_action_seq {
                    continue;
                }
                self.last_executed_action_seq = seq;
            }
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
                    executed = true;
                }
                "setRangeValue" => {
                    if let Some(num) = act.get("value").and_then(|v| {
                        v.as_f64()
                            .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
                    }) {
                        if num.is_finite() {
                            let _ = self.ferro.call(
                                "FerroUI.invokePattern",
                                json!({
                                    "nodeId": node_id,
                                    "pattern": "set_range_value",
                                    "rangeValue": num
                                }),
                            );
                            executed = true;
                        }
                    }
                }
                "focus" => {
                    let _ = self.ferro.call("DOM.focus", json!({ "nodeId": node_id }));
                    self.focused_is_password = self.password_node_ids.contains(&node_id);
                    self.focus_sync_needed = false;
                    executed = true;
                }
                "selectAll" => {
                    let _ = self.ferro.call(
                        "FerroUI.invokePattern",
                        json!({
                            "nodeId": node_id,
                            "pattern": "select_all"
                        }),
                    );
                    executed = true;
                }
                "scrollIntoView" => {
                    let _ = self
                        .ferro
                        .call("DOM.scrollIntoViewIfNeeded", json!({ "nodeId": node_id }));
                    executed = true;
                }
                "invoke" | "click" => {
                    let hint = act.get("hint").and_then(Value::as_str).unwrap_or("");
                    let patterns: &[&str] = match hint {
                        "toggle" => &["toggle", "invoke"],
                        "select" => &["select", "invoke"],
                        "expand" => &["expand", "invoke"],
                        "collapse" => &["collapse", "invoke"],
                        _ => &["invoke", "toggle", "select", "expand"],
                    };
                    for pattern in patterns {
                        if self
                            .ferro
                            .call(
                                "FerroUI.invokePattern",
                                json!({
                                    "nodeId": node_id,
                                    "pattern": pattern
                                }),
                            )
                            .is_ok()
                        {
                            break;
                        }
                    }
                    executed = true;
                }
                _ => {}
            }
        }
        if executed {
            self.dirty = true;
        }
        executed
    }

    /// Fallback drain for CDP clients that have not called `Runtime.enable` (so `Runtime.bindingCalled`
    /// push notifications are not active on their session).
    fn drain_dom_actions_and_mark_dirty(&mut self) {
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
        let _ = self.execute_dom_actions(actions);
    }

    /// Mirrors text/backspace/select-all edits that the automation client itself sent to an active
    /// `<input type="password">` so `expect(pw).toHaveValue(...)` works without `FerroUI.getSnapshot`
    /// ever disclosing plaintext passwords over CDP.
    fn mirror_password_input_to_chrome(&mut self, method: &str, params: &Value) {
        if method == "Input.insertText" {
            if self.password_node_ids.is_empty() {
                return;
            }
            let Some(text) = params.get("text").and_then(Value::as_str) else {
                return;
            };
            let Ok(encoded) = serde_json::to_string(text) else {
                return;
            };
            let js = format!(
                "(function(t){{const el=document.activeElement;if(!el||el.tagName!=='INPUT'||el.type!=='password')return;window.__ferrouiSyncing=true;try{{const s=el.selectionStart??el.value.length;const e=el.selectionEnd??el.value.length;el.setRangeText(t,s,e,'end');}}finally{{window.__ferrouiSyncing=false;}}}})({encoded})"
            );
            let _ = self.ctrl.call("Runtime.evaluate", json!({ "expression": js }));
            return;
        }
        if method == "Input.dispatchKeyEvent" && self.focused_is_password {
            let ev_type = params.get("type").and_then(Value::as_str).unwrap_or("");
            let mods = params.get("modifiers").and_then(Value::as_u64).unwrap_or(0);
            let key = params.get("key").and_then(Value::as_str).unwrap_or("");
            let is_key_down = matches!(ev_type, "keyDown" | "rawKeyDown");
            let select_all_mod = if cfg!(target_os = "macos") {
                mods == 4
            } else {
                mods == 2
            };
            if is_key_down && select_all_mod && key.eq_ignore_ascii_case("a") {
                let js = "(function(){const el=document.activeElement;if(!el||el.tagName!=='INPUT'||el.type!=='password')return;window.__ferrouiSyncing=true;try{el.select();}finally{window.__ferrouiSyncing=false;}})()";
                let _ = self.ctrl.call("Runtime.evaluate", json!({ "expression": js }));
                return;
            }
            if (mods & !8) != 0 {
                return;
            }
            let shift_held = (mods & 8) != 0;
            if is_key_down && matches!(key, "ArrowLeft" | "ArrowRight" | "Home" | "End") {
                let js = format!(
                    "(function(k,sh){{const el=document.activeElement;if(!el||el.tagName!=='INPUT'||el.type!=='password')return;window.__ferrouiSyncing=true;try{{const len=el.value.length;let s=el.selectionStart??len;let e=el.selectionEnd??len;if(k==='ArrowLeft'){{if(sh){{s=Math.max(0,s-1);el.setSelectionRange(s,e);}}else{{const p=(s!==e)?s:Math.max(0,s-1);el.setSelectionRange(p,p);}}}}else if(k==='ArrowRight'){{if(sh){{e=Math.min(len,e+1);el.setSelectionRange(s,e);}}else{{const p=(s!==e)?e:Math.min(len,e+1);el.setSelectionRange(p,p);}}}}else if(k==='Home'){{el.setSelectionRange(0,sh?e:0);}}else if(k==='End'){{el.setSelectionRange(sh?s:len,len);}}}}finally{{window.__ferrouiSyncing=false;}}}})({:?},{shift_held})",
                    key
                );
                let _ = self.ctrl.call("Runtime.evaluate", json!({ "expression": js }));
            } else if is_key_down && key == "Backspace" {
                let js = "(function(){const el=document.activeElement;if(!el||el.tagName!=='INPUT'||el.type!=='password')return;window.__ferrouiSyncing=true;try{const s=el.selectionStart??el.value.length;const e=el.selectionEnd??el.value.length;if(s!==e){el.setRangeText('',s,e,'end');}else if(s>0){el.setRangeText('',s-1,s,'end');}}finally{window.__ferrouiSyncing=false;}})()";
                let _ = self.ctrl.call("Runtime.evaluate", json!({ "expression": js }));
            } else if is_key_down && key == "Delete" {
                let js = "(function(){const el=document.activeElement;if(!el||el.tagName!=='INPUT'||el.type!=='password')return;window.__ferrouiSyncing=true;try{const s=el.selectionStart??el.value.length;const e=el.selectionEnd??el.value.length;if(s!==e){el.setRangeText('',s,e,'end');}else if(s<el.value.length){el.setRangeText('',s,s+1,'end');}}finally{window.__ferrouiSyncing=false;}})()";
                let _ = self.ctrl.call("Runtime.evaluate", json!({ "expression": js }));
            } else if matches!(ev_type, "keyDown" | "char") {
                if let Some(text) = params
                    .get("text")
                    .and_then(Value::as_str)
                    .filter(|t| !t.is_empty() && !t.chars().all(char::is_control))
                {
                    if let Ok(encoded) = serde_json::to_string(text) {
                        let js = format!(
                            "(function(t){{const el=document.activeElement;if(!el||el.tagName!=='INPUT'||el.type!=='password')return;window.__ferrouiSyncing=true;try{{const s=el.selectionStart??el.value.length;const e=el.selectionEnd??el.value.length;el.setRangeText(t,s,e,'end');}}finally{{window.__ferrouiSyncing=false;}}}})({encoded})"
                        );
                        let _ = self.ctrl.call("Runtime.evaluate", json!({ "expression": js }));
                    }
                }
            }
        }
    }

    fn execute_ferroui_only(&mut self, method: &str, params: Value) -> Result<Value> {
        if method == "Page.navigate" {
            if let Some(url) = params.get("url").and_then(Value::as_str) {
                self.current_url = url.to_owned();
            }
            let _ = self.ferro.call(method, params)?;
            self.dirty = true;
            let _ = self.sync_from_ferroui(false);
            let seq = self.next_nav_seq;
            self.next_nav_seq = self.next_nav_seq.saturating_add(1);
            return Ok(json!({
                "frameId": self.main_frame_id,
                "loaderId": format!("ferroui-nav-{seq}")
            }));
        }
        if method == "Page.reload" {
            let _ = self.ferro.call(method, params)?;
            self.dirty = true;
            let _ = self.sync_from_ferroui(false);
            let seq = self.next_nav_seq;
            self.next_nav_seq = self.next_nav_seq.saturating_add(1);
            return Ok(json!({
                "frameId": self.main_frame_id,
                "loaderId": format!("ferroui-reload-{seq}"),
                "url": self.current_url
            }));
        }
        if method == "Page.navigateToHistoryEntry" {
            let res = self.ferro.call(method, params)?;
            self.dirty = true;
            let _ = self.sync_from_ferroui(false);
            return Ok(res);
        }
        let is_text_input = matches!(method, "Input.insertText" | "Input.dispatchKeyEvent");
        if is_text_input && self.focus_sync_needed && !self.password_node_ids.is_empty() {
            let _ = self.sync_from_ferroui(false);
        }
        let mirror_params = is_text_input.then(|| params.clone());
        let focus_may_move = matches!(
            method,
            "Input.dispatchMouseEvent"
                | "Input.dispatchTouchEvent"
                | "Input.emulateTouchFromMouseEvent"
                | "FerroUI.invokeAction"
                | "FerroUI.invokePattern"
        ) || (method == "Input.dispatchKeyEvent"
            && params.get("key").and_then(Value::as_str) == Some("Tab"));
        let res = self.ferro.call(method, params)?;
        if let Some(ref mp) = mirror_params {
            self.mirror_password_input_to_chrome(method, mp);
        }
        let mutates = method.starts_with("Input.")
            || matches!(
                method,
                "FerroUI.invokeAction" | "FerroUI.invokePattern" | "FerroUI.setProperty"
            );
        if mutates {
            // Defer snapshot sync until the next ChromiumSynced query (coalescing mouseMoved +
            // mousePressed + mouseReleased or multi-character typing bursts into a single sync).
            self.dirty = true;
            if focus_may_move {
                self.focus_sync_needed = true;
            }
        }
        Ok(res)
    }

    fn apply_dual_to_ferroui(&mut self, method: &str, params: &Value) {
        let _ = self.ferro.call(method, params.clone());
        if method == "Emulation.setDeviceMetricsOverride" {
            self.client_emulation_override = true;
            let w = params.get("width").and_then(Value::as_f64).unwrap_or(0.0);
            let h = params.get("height").and_then(Value::as_f64).unwrap_or(0.0);
            let dpr = params
                .get("deviceScaleFactor")
                .and_then(Value::as_f64)
                .filter(|&s| s.is_finite() && s > 0.0)
                .unwrap_or(self.last_viewport.2 as f64 / 100.0);
            if w >= 1.0 && h >= 1.0 {
                self.last_viewport = (w.round() as u32, h.round() as u32, (dpr * 100.0).round() as u32);
            }
        } else if method == "Emulation.clearDeviceMetricsOverride" {
            self.client_emulation_override = false;
            self.last_viewport = (0, 0, 0);
        }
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

fn is_valid_port(port: &str) -> bool {
    !port.is_empty()
        && port.bytes().all(|b| b.is_ascii_digit())
        && port.parse::<u16>().is_ok_and(|p| p >= 1)
}

pub(crate) fn is_loopback_host(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.contains('@')
        || trimmed.contains('/')
        || trimmed.contains('?')
        || trimmed.contains('#')
        || trimmed
            .bytes()
            .any(|b| b.is_ascii_whitespace() || b.is_ascii_control())
    {
        return false;
    }
    let host = if let Some(rest) = trimmed.strip_prefix('[') {
        let Some((inner, tail)) = rest.split_once(']') else {
            return false;
        };
        if !tail.is_empty() {
            let Some(port) = tail.strip_prefix(':') else {
                return false;
            };
            if !is_valid_port(port) {
                return false;
            }
        }
        inner
    } else if let Some((h, port)) = trimmed.split_once(':') {
        if port.contains(':') || !is_valid_port(port) {
            return false;
        }
        h
    } else {
        trimmed
    };
    host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1" || host == "::1"
}

#[cfg(test)]
pub(crate) fn is_loopback_origin(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("null") {
        return false;
    }
    let Some(rest) = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("https://"))
        .or_else(|| trimmed.strip_prefix("ws://"))
        .or_else(|| trimmed.strip_prefix("wss://"))
    else {
        return false;
    };
    if rest.contains('/')
        || rest.contains('?')
        || rest.contains('#')
        || rest.contains('@')
        || rest
            .bytes()
            .any(|b| b.is_ascii_whitespace() || b.is_ascii_control())
    {
        return false;
    }
    is_loopback_host(rest)
}

pub(crate) fn is_allowed_bridge_host(raw: &str, bound_port: u16) -> bool {
    let trimmed = raw.trim();
    if !is_loopback_host(trimmed) {
        return false;
    }
    let port_opt = if let Some(rest) = trimmed.strip_prefix('[') {
        rest.split_once(']')
            .and_then(|(_, tail)| tail.strip_prefix(':'))
            .and_then(|p| p.parse::<u16>().ok())
    } else if let Some((_, p)) = trimmed.split_once(':') {
        p.parse::<u16>().ok()
    } else {
        None
    };
    match port_opt {
        Some(port) => port == bound_port,
        None => true,
    }
}

pub(crate) fn is_allowed_bridge_origin(raw: &str, bound_port: u16) -> bool {
    let trimmed = raw.trim();
    if trimmed == "devtools://devtools" || trimmed == "chrome-devtools://devtools" {
        return true;
    }
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("null") {
        return false;
    }
    let Some((scheme, rest)) = trimmed.split_once("://") else {
        return false;
    };
    if !matches!(scheme, "http" | "https" | "ws" | "wss") {
        return false;
    }
    if rest.contains('/')
        || rest.contains('?')
        || rest.contains('#')
        || rest.contains('@')
        || rest
            .bytes()
            .any(|b| b.is_ascii_whitespace() || b.is_ascii_control())
    {
        return false;
    }
    let default_port: u16 = if matches!(scheme, "https" | "wss") {
        443
    } else {
        80
    };
    if !is_loopback_host(rest) {
        return false;
    }
    let port_opt = if let Some(inner) = rest.strip_prefix('[') {
        inner
            .split_once(']')
            .and_then(|(_, tail)| tail.strip_prefix(':'))
            .and_then(|p| p.parse::<u16>().ok())
    } else if let Some((_, p)) = rest.split_once(':') {
        p.parse::<u16>().ok()
    } else {
        None
    };
    port_opt.unwrap_or(default_port) == bound_port
}

fn read_bounded_line<R: BufRead>(
    reader: &mut R,
    out: &mut String,
    remaining_budget: usize,
) -> io::Result<Option<usize>> {
    out.clear();
    let n = reader
        .take((remaining_budget + 1) as u64)
        .read_line(out)?;
    if n == 0 {
        return Ok(Some(0));
    }
    if n > remaining_budget {
        return Ok(None);
    }
    Ok(Some(n))
}

fn serve_bridge_conn(
    stream: TcpStream,
    bridge_addr: SocketAddr,
    chrome_port: u16,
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
    match read_bounded_line(&mut reader, &mut req_line, MAX_BRIDGE_HEADER_BYTES) {
        Ok(Some(0)) | Err(_) => return,
        Ok(None) => {
            let _ = write_http_json(
                &mut writer,
                400,
                None,
                &json!({ "error": "HTTP request header exceeds maximum allowed size" }),
            );
            return;
        }
        Ok(Some(_)) => {}
    }
    raw_head.extend_from_slice(req_line.as_bytes());
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("GET").to_owned();
    let path = parts.next().unwrap_or("/").to_owned();
    let clean_path = path.split('?').next().unwrap_or(&path).trim_end_matches('/');

    let mut is_ws_upgrade = false;
    let mut host_hdr: Option<String> = None;
    let mut host_count: usize = 0;
    let mut origin_hdr: Option<String> = None;
    let mut origin_count: usize = 0;
    loop {
        let mut hline = String::new();
        let remaining = MAX_BRIDGE_HEADER_BYTES.saturating_sub(raw_head.len());
        match read_bounded_line(&mut reader, &mut hline, remaining) {
            Ok(Some(0)) | Err(_) => return,
            Ok(None) => {
                let _ = write_http_json(
                    &mut writer,
                    400,
                    None,
                    &json!({ "error": "HTTP request headers exceed 64 KiB limit" }),
                );
                return;
            }
            Ok(Some(_)) => {}
        }
        raw_head.extend_from_slice(hline.as_bytes());
        let h = hline.trim();
        if h.is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            let val = v.trim();
            if k.eq_ignore_ascii_case("upgrade") && val.to_ascii_lowercase().contains("websocket") {
                is_ws_upgrade = true;
            } else if k.eq_ignore_ascii_case("host") {
                host_count += 1;
                host_hdr = Some(val.to_owned());
            } else if k.eq_ignore_ascii_case("origin") {
                origin_count += 1;
                origin_hdr = Some(val.to_owned());
            }
        }
    }

    if host_count != 1 {
        let _ = write_http_json(
            &mut writer,
            400,
            None,
            &json!({ "error": "missing or duplicate Host header" }),
        );
        return;
    }
    if origin_count > 1 {
        let _ = write_http_json(
            &mut writer,
            400,
            None,
            &json!({ "error": "duplicate Origin header" }),
        );
        return;
    }
    let host_val = host_hdr.as_deref().unwrap_or("");
    if !is_allowed_bridge_host(host_val, bridge_addr.port()) {
        let _ = write_http_json(
            &mut writer,
            403,
            None,
            &json!({ "error": "forbidden Host header" }),
        );
        return;
    }
    if let Some(ref origin) = origin_hdr {
        if !is_allowed_bridge_origin(origin, bridge_addr.port()) {
            let _ = write_http_json(
                &mut writer,
                403,
                None,
                &json!({ "error": "forbidden Origin header" }),
            );
            return;
        }
    }
    let cors_origin = origin_hdr.as_deref();
    let public_host = {
        let h = host_val.trim();
        let has_port = if h.starts_with('[') {
            h.split_once(']')
                .is_some_and(|(_, tail)| tail.starts_with(':'))
        } else {
            h.contains(':')
        };
        if has_port {
            h.to_owned()
        } else {
            format!("{h}:{}", bridge_addr.port())
        }
    };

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
                    cors_origin,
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
    // `/json/version` and `/json/protocol` are answered without taking the backend mutex.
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
                Value::String(format!("ws://{public_host}/devtools/browser")),
            );
            let _ = write_http_json(&mut writer, 200, cors_origin, &Value::Object(obj));
        }
        "/json" | "/json/list" => {
            let title = {
                let Ok(mut guard) = backend.lock() else { return };
                let _ = guard.sync_from_ferroui(false);
                guard.last_title.clone()
            };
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
                            Value::String(format!("ws://{public_host}/devtools/page/{id}")),
                        );
                    }
                }
            }
            let _ = write_http_json(&mut writer, 200, cors_origin, &Value::Array(targets));
        }
        "/json/protocol" => {
            let body = http_get_localhost(chrome_port, "/json/protocol")
                .ok()
                .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                .unwrap_or_else(|| {
                    json!({ "version": { "major": "1", "minor": "3" }, "domains": [] })
                });
            let _ = write_http_json(&mut writer, 200, cors_origin, &body);
        }
        _ => {
            let _ = write_http_json(
                &mut writer,
                404,
                cors_origin,
                &json!({ "error": format!("unknown endpoint {clean_path}") }),
            );
        }
    }
}

fn write_http_json(
    writer: &mut TcpStream,
    status: u16,
    cors_origin: Option<&str>,
    value: &Value,
) -> io::Result<()> {
    let bytes = serde_json::to_vec(value).unwrap_or_else(|_| b"{}".to_vec());
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        _ => "Not Found",
    };
    let cors_headers = match cors_origin {
        Some(origin) => format!("Access-Control-Allow-Origin: {origin}\r\nVary: Origin\r\n"),
        None => String::new(),
    };
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-cache\r\n{cors_headers}Connection: close\r\n\r\n",
        bytes.len()
    );
    writer.write_all(header.as_bytes())?;
    writer.write_all(&bytes)?;
    writer.flush()
}

fn ws_send_nb<S: Read + Write>(ws: &mut WebSocket<S>, msg: Message) -> bool {
    let deadline = Instant::now() + Duration::from_secs(10);
    match ws.write(msg) {
        Ok(()) => {}
        Err(tungstenite::Error::Io(ref e))
            if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted) => {}
        Err(_) => return false,
    }
    loop {
        match ws.flush() {
            Ok(()) => return true,
            Err(tungstenite::Error::Io(ref e))
                if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted) =>
            {
                if Instant::now() >= deadline {
                    return false;
                }
                thread::sleep(Duration::from_micros(200));
            }
            Err(_) => return false,
        }
    }
}

struct ProxySessionState {
    post_eval_ids: HashMap<u64, Option<String>>,
    binding_sessions: HashSet<Option<String>>,
    pending_binding_acks: HashMap<u64, Option<String>>,
    pending_binding_actions: Vec<Value>,
}

impl ProxySessionState {
    fn new() -> Self {
        Self {
            post_eval_ids: HashMap::new(),
            binding_sessions: HashSet::new(),
            pending_binding_acks: HashMap::new(),
            pending_binding_actions: Vec::new(),
        }
    }

    /// Processes a Chromium text frame; returns `Some(txt)` when the frame should be forwarded to
    /// the client, or `None` when it was an internal bridge binding ack/event swallowed locally.
    fn handle_chrome_text(
        &mut self,
        txt: tungstenite::Utf8Bytes,
        backend: &Arc<Mutex<BridgeBackend>>,
    ) -> Option<tungstenite::Utf8Bytes> {
        let needs_inspect = !self.pending_binding_acks.is_empty()
            || !self.post_eval_ids.is_empty()
            || txt.contains("__ferrouiAction")
            || txt.contains("Target.detachedFromTarget");
        if !needs_inspect {
            return Some(txt);
        }
        let Ok(val) = serde_json::from_str::<Value>(txt.as_str()) else {
            return Some(txt);
        };
        if let Some(resp_id) = val.get("id").and_then(Value::as_u64) {
            if let Some(sess_key) = self.pending_binding_acks.remove(&resp_id) {
                if val.get("error").is_none() {
                    self.binding_sessions.insert(sess_key);
                }
                return None;
            }
            if let Some(sess_key) = self.post_eval_ids.remove(&resp_id) {
                if !self.pending_binding_actions.is_empty() {
                    let actions = std::mem::take(&mut self.pending_binding_actions);
                    if let Ok(mut b) = backend.lock() {
                        let _ = b.execute_dom_actions(&actions);
                    }
                } else if !self.binding_sessions.contains(&sess_key) {
                    // Fallback for CDP clients that have not called `Runtime.enable`.
                    if let Ok(mut b) = backend.lock() {
                        b.drain_dom_actions_and_mark_dirty();
                    }
                }
            }
            return Some(txt);
        }
        if let Some(method) = val.get("method").and_then(Value::as_str) {
            if method == "Runtime.bindingCalled"
                && val
                    .get("params")
                    .and_then(|p| p.get("name"))
                    .and_then(Value::as_str)
                    == Some("__ferrouiAction")
            {
                if let Some(payload_str) = val
                    .get("params")
                    .and_then(|p| p.get("payload"))
                    .and_then(Value::as_str)
                {
                    if let Ok(act) = serde_json::from_str::<Value>(payload_str) {
                        if self.pending_binding_actions.len() >= MAX_PENDING_BINDING_ACTIONS {
                            let drop_count =
                                self.pending_binding_actions.len() - MAX_PENDING_BINDING_ACTIONS + 1;
                            self.pending_binding_actions.drain(..drop_count);
                        }
                        self.pending_binding_actions.push(act);
                    }
                }
                if self.post_eval_ids.is_empty() && !self.pending_binding_actions.is_empty() {
                    let actions = std::mem::take(&mut self.pending_binding_actions);
                    if let Ok(mut b) = backend.lock() {
                        let _ = b.execute_dom_actions(&actions);
                    }
                }
                return None;
            }
            if method == "Target.detachedFromTarget" {
                if let Some(sid) = val
                    .get("params")
                    .and_then(|p| p.get("sessionId"))
                    .and_then(Value::as_str)
                {
                    let detached = Some(sid.to_owned());
                    self.binding_sessions.remove(&detached);
                    self.post_eval_ids.retain(|_, v| v != &detached);
                    self.pending_binding_acks.retain(|_, v| v != &detached);
                }
            }
        }
        Some(txt)
    }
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
    let mut chrome_ws = connect_ws_configured(
        upstream_ws_url,
        None,
        Some(Duration::from_secs(30)),
    )
    .map_err(|e| io::Error::other(e.to_string()))?;

    client_ws.get_mut().stream.set_nonblocking(true)?;
    let _ = client_ws.get_mut().stream.set_nodelay(true);
    if let MaybeTlsStream::Plain(tcp) = chrome_ws.get_mut() {
        let _ = tcp.set_nonblocking(true);
        let _ = tcp.set_nodelay(true);
    }

    let mut state = ProxySessionState::new();
    let mut next_internal_id: u64 = 1_900_000_000;
    let mut seen_client_ids: HashSet<u64> = HashSet::new();
    let alloc_internal_id = |next: &mut u64,
                             seen: &HashSet<u64>,
                             pending_acks: &HashMap<u64, Option<String>>,
                             post_evals: &HashMap<u64, Option<String>>|
     -> u64 {
        const MIN_ID: u64 = 1_900_000_000;
        const MAX_ID: u64 = i32::MAX as u64 - 16;
        for _ in 0..4096 {
            let cand = *next;
            *next = if cand >= MAX_ID { MIN_ID } else { cand + 1 };
            if !seen.contains(&cand)
                && !pending_acks.contains_key(&cand)
                && !post_evals.contains_key(&cand)
            {
                return cand;
            }
        }
        let cand = *next;
        *next = if cand >= MAX_ID { MIN_ID } else { cand + 1 };
        cand
    };
    let mut last_idle_sync = Instant::now();
    let mut idle_spins: u32 = 0;

    while !stop.load(Ordering::Acquire) {
        // 1. Drain client -> FerroUI / Chromium commands.
        let mut client_activity = false;
        loop {
            match client_ws.read() {
                Ok(Message::Text(txt)) => {
                    client_activity = true;
                    let Ok(msg) = serde_json::from_str::<Value>(txt.as_str()) else {
                        if !ws_send_nb(&mut chrome_ws, Message::Text(txt)) {
                            return Ok(());
                        }
                        continue;
                    };
                    let id = msg.get("id").and_then(Value::as_u64);
                    if let Some(cid) = id {
                        if cid >= 1_900_000_000 {
                            if seen_client_ids.len() >= 4096 {
                                seen_client_ids.clear();
                            }
                            seen_client_ids.insert(cid);
                        }
                    }
                    let session_id = msg.get("sessionId").and_then(Value::as_str);
                    let sess_key = session_id.map(ToOwned::to_owned);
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
                            let is_text_input =
                                matches!(method, "Input.insertText" | "Input.dispatchKeyEvent");
                            let pre_actions = if is_text_input {
                                std::mem::take(&mut state.pending_binding_actions)
                            } else {
                                Vec::new()
                            };
                            let reply = {
                                let Ok(mut b) = backend.lock() else { break };
                                if is_text_input {
                                    if !pre_actions.is_empty() {
                                        let _ = b.execute_dom_actions(&pre_actions);
                                    }
                                    b.drain_dom_actions_and_mark_dirty();
                                }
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
                                if !ws_send_nb(
                                    &mut client_ws,
                                    Message::Text(resp.to_string().into()),
                                ) {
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
                                        "method": "Page.lifecycleEvent",
                                        "params": {
                                            "frameId": frame_id,
                                            "loaderId": loader_id,
                                            "name": "networkIdle",
                                            "timestamp": 0.0
                                        }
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
                                    if !ws_send_nb(
                                        &mut client_ws,
                                        Message::Text(ev.to_string().into()),
                                    ) {
                                        return Ok(());
                                    }
                                }
                            }
                        }
                        CdpRoute::DualRoute => {
                            if let Ok(mut b) = backend.lock() {
                                b.apply_dual_to_ferroui(method, &params);
                            }
                            if !ws_send_nb(&mut chrome_ws, Message::Text(txt)) {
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
                                    let probe_id = alloc_internal_id(
                                        &mut next_internal_id,
                                        &seen_client_ids,
                                        &state.pending_binding_acks,
                                        &state.post_eval_ids,
                                    );
                                    let mut probe = json!({
                                        "id": probe_id,
                                        "method": "DOM.describeNode",
                                        "params": Value::Object(desc_params),
                                    });
                                    if let Some(sid) = session_id {
                                        probe["sessionId"] = Value::String(sid.to_owned());
                                    }
                                    if !ws_send_nb(
                                        &mut chrome_ws,
                                        Message::Text(probe.to_string().into()),
                                    ) {
                                        return Ok(());
                                    }
                                    // Synchronously await the probe reply before reading further
                                    // client commands so pipelined `Input.*` keystrokes never
                                    // overtake `DOM.focus` or `DOM.scrollIntoViewIfNeeded`.
                                    let deadline = Instant::now() + Duration::from_secs(2);
                                    while Instant::now() < deadline
                                        && !stop.load(Ordering::Acquire)
                                    {
                                        match chrome_ws.read() {
                                            Ok(Message::Text(ctext)) => {
                                                if let Ok(cval) =
                                                    serde_json::from_str::<Value>(ctext.as_str())
                                                {
                                                    if cval.get("id").and_then(Value::as_u64)
                                                        == Some(probe_id)
                                                    {
                                                        if let Some(ferro_id) =
                                                            extract_ferroui_node_id(&cval)
                                                        {
                                                            if let Ok(mut b) = backend.lock() {
                                                                let _ = b.ferro.call(
                                                                    ferro_method,
                                                                    json!({ "nodeId": ferro_id }),
                                                                );
                                                                if ferro_method == "DOM.focus" {
                                                                    b.focused_is_password = b
                                                                        .password_node_ids
                                                                        .contains(&ferro_id);
                                                                    b.focus_sync_needed = false;
                                                                }
                                                                b.dirty = true;
                                                                if ferro_method
                                                                    == "DOM.scrollIntoViewIfNeeded"
                                                                {
                                                                    let _ =
                                                                        b.sync_from_ferroui(true);
                                                                }
                                                            }
                                                        }
                                                        break;
                                                    }
                                                }
                                                if let Some(fwd) =
                                                    state.handle_chrome_text(ctext, &backend)
                                                {
                                                    if !ws_send_nb(
                                                        &mut client_ws,
                                                        Message::Text(fwd),
                                                    ) {
                                                        return Ok(());
                                                    }
                                                }
                                            }
                                            Ok(Message::Ping(_)) => {
                                                let _ = chrome_ws.flush();
                                            }
                                            Ok(Message::Close(_)) => {
                                                let _ = client_ws.close(None);
                                                return Ok(());
                                            }
                                            Ok(_) => {}
                                            Err(tungstenite::Error::Io(e))
                                                if matches!(
                                                    e.kind(),
                                                    io::ErrorKind::WouldBlock
                                                        | io::ErrorKind::TimedOut
                                                        | io::ErrorKind::Interrupted
                                                ) =>
                                            {
                                                thread::sleep(Duration::from_micros(200));
                                            }
                                            Err(_) => return Ok(()),
                                        }
                                    }
                                    if let Some(req_id) = id {
                                        if state.post_eval_ids.len() >= MAX_POST_EVAL_IDS {
                                            state.post_eval_ids.clear();
                                        }
                                        state.post_eval_ids.insert(req_id, sess_key);
                                    }
                                    if !ws_send_nb(&mut chrome_ws, Message::Text(txt)) {
                                        return Ok(());
                                    }
                                    continue;
                                }
                            }
                            if method == "Runtime.disable" {
                                state.binding_sessions.remove(&sess_key);
                            }
                            if let Some(req_id) = id {
                                if matches!(
                                    method,
                                    "Runtime.callFunctionOn"
                                        | "Runtime.evaluate"
                                        | "DOM.scrollIntoViewIfNeeded"
                                        | "DOM.focus"
                                ) {
                                    if state.post_eval_ids.len() >= MAX_POST_EVAL_IDS {
                                        state.post_eval_ids.clear();
                                    }
                                    state.post_eval_ids.insert(req_id, sess_key.clone());
                                }
                            }
                            if !ws_send_nb(&mut chrome_ws, Message::Text(txt)) {
                                return Ok(());
                            }
                            if method == "Runtime.enable" {
                                // Register push binding so JS DOM mutations reach FerroUI via
                                // `Runtime.bindingCalled` without an extra drain RTT on read queries.
                                let bind_id = alloc_internal_id(
                                    &mut next_internal_id,
                                    &seen_client_ids,
                                    &state.pending_binding_acks,
                                    &state.post_eval_ids,
                                );
                                let mut bind_req = json!({
                                    "id": bind_id,
                                    "method": "Runtime.addBinding",
                                    "params": { "name": "__ferrouiAction" }
                                });
                                if let Some(sid) = session_id {
                                    bind_req["sessionId"] = Value::String(sid.to_owned());
                                }
                                state.pending_binding_acks.insert(bind_id, sess_key);
                                if !ws_send_nb(
                                    &mut chrome_ws,
                                    Message::Text(bind_req.to_string().into()),
                                ) {
                                    return Ok(());
                                }
                            }
                        }
                        CdpRoute::ChromiumPassthrough => {
                            if method == "Page.navigate" {
                                if let Ok(mut b) = backend.lock() {
                                    b.last_nodes.clear();
                                    b.last_order.clear();
                                    b.last_meta_sig.clear();
                                    b.dirty = true;
                                }
                            }
                            if !ws_send_nb(&mut chrome_ws, Message::Text(txt)) {
                                return Ok(());
                            }
                        }
                    }
                }
                Ok(Message::Ping(_)) => {
                    let _ = client_ws.flush();
                }
                Ok(Message::Close(_)) => {
                    let _ = chrome_ws.close(None);
                    return Ok(());
                }
                Ok(_) => {}
                Err(tungstenite::Error::Io(e))
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock
                            | io::ErrorKind::TimedOut
                            | io::ErrorKind::Interrupted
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
                    if let Some(fwd) = state.handle_chrome_text(txt, &backend) {
                        if !ws_send_nb(&mut client_ws, Message::Text(fwd)) {
                            return Ok(());
                        }
                    }
                }
                Ok(Message::Ping(_)) => {
                    let _ = chrome_ws.flush();
                }
                Ok(Message::Close(_)) => {
                    let _ = client_ws.close(None);
                    return Ok(());
                }
                Ok(_) => {}
                Err(tungstenite::Error::Io(e))
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock
                            | io::ErrorKind::TimedOut
                            | io::ErrorKind::Interrupted
                    ) =>
                {
                    break;
                }
                Err(_) => return Ok(()),
            }
        }

        if client_activity || chrome_activity {
            idle_spins = 0;
        } else {
            if last_idle_sync.elapsed() >= Duration::from_millis(75) {
                if let Ok(mut b) = backend.try_lock() {
                    let _ = b.sync_from_ferroui(false);
                }
                last_idle_sync = Instant::now();
            }
            idle_spins = idle_spins.saturating_add(1);
            if idle_spins < 16 {
                thread::yield_now();
            } else if idle_spins < 40 {
                thread::sleep(Duration::from_micros(250));
            } else if idle_spins < 80 {
                thread::sleep(Duration::from_millis(1));
            } else {
                thread::sleep(Duration::from_millis(4));
            }
        }
    }
    let _ = client_ws.close(None);
    let _ = chrome_ws.close(None);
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
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = &config.working_dir {
        cmd.current_dir(dir);
    }
    for (k, v) in &config.env {
        cmd.env(k, v);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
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
            kill_child_tree(&mut child);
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

fn resolve_ferroui_page_ws(
    http_url: &str,
    timeout: Duration,
    mut child: Option<&mut Child>,
) -> Result<String> {
    let port = parse_http_port(http_url)?;
    let started = Instant::now();
    loop {
        if let Ok(body) = http_get_localhost(port, "/json/list") {
            if let Ok(Value::Array(targets)) = serde_json::from_str::<Value>(&body) {
                if let Some(ws) = targets
                    .iter()
                    .filter(|t| t["type"].as_str() == Some("page"))
                    .find_map(|t| t["webSocketDebuggerUrl"].as_str())
                    .or_else(|| {
                        targets
                            .iter()
                            .find_map(|t| t["webSocketDebuggerUrl"].as_str())
                    })
                {
                    return Ok(ws.to_owned());
                }
            }
        }
        if let Some(proc) = child.as_deref_mut() {
            if let Ok(Some(status)) = proc.try_wait() {
                return Err(AutomationError::transport(format!(
                    "FerroUI app exited early ({status}) before exposing a CDP page target at {http_url}"
                )));
            }
        }
        if started.elapsed() >= timeout {
            return Err(AutomationError::timeout(format!(
                "FerroUI CDP endpoint at {http_url} did not advertise a page target within {timeout:?}"
            )));
        }
        thread::sleep(Duration::from_millis(25));
    }
}

fn wait_for_chrome_endpoints(
    port: u16,
    timeout: Duration,
    mut child: Option<&mut Child>,
) -> Result<(String, String, String)> {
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
        if let Some(proc) = child.as_deref_mut() {
            if let Ok(Some(status)) = proc.try_wait() {
                return Err(AutomationError::transport(format!(
                    "headless Chromium exited early ({status}) before exposing CDP endpoints on 127.0.0.1:{port}"
                )));
            }
        }
        if started.elapsed() >= timeout {
            return Err(AutomationError::timeout(format!(
                "headless Chromium on 127.0.0.1:{port} did not expose CDP endpoints within {timeout:?}"
            )));
        }
        thread::sleep(Duration::from_millis(25));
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
<style id="ferroui-projection-style">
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
/// Mirrors every `FerroUI.getSnapshot` node (full snapshots via `window.__ferrouiProject` and
/// incremental per-node diffs via `window.__ferrouiApplyDelta`) into canonical semantic
/// HTML/WAI-ARIA elements at exact `position: fixed` DIP geometry while forwarding DOM-initiated
/// mutations (`fill`, `selectAll`, `focus`, `scrollIntoView`, synthetic `click`) synchronously
/// over the `window.__ferrouiAction` CDP push binding AND the `window.__ferrouiPendingActions`
/// ring queue (deduplicated by `(epoch, seq)`).
pub const PROJECTION_RUNTIME_JS: &str = r#"
(function() {
  if (typeof window.__ferrouiProject === 'function' && typeof window.__ferrouiApplyDelta === 'function') return;
  window.__ferrouiPendingActions = [];
  window.__ferrouiActionEpoch = String(Date.now()) + '-' + Math.random().toString(36).slice(2, 8);
  window.__ferrouiActionSeq = 0;
  window.__ferrouiSyncing = false;
  window.__ferrouiNodes = new Map();
  window.__ferrouiSnapshotNodes = new Map();

  const PROJECTION_CSS = 'html,body{margin:0;padding:0;width:100%;height:100%;overflow:hidden;background:transparent;font-family:system-ui,sans-serif;}#ferroui-root{position:fixed;left:0;top:0;width:100%;height:100%;pointer-events:none;}#ferroui-root *{box-sizing:border-box;margin:0;padding:0;border:0;outline:none;background:transparent;color:transparent;appearance:none;-webkit-appearance:none;}';
  const SCROLL_CLIP_TYPES = new Set(['ScrollViewer', 'ScrollView', 'ListBox', 'ListView', 'TreeView', 'DataGrid', 'TreeDataGrid']);

  function classify(node) {
    const role = (node.role || '').toLowerCase();
    const ct = node.controlType || '';
    const isPassword = Boolean(node.isPassword) || ct.includes('Password');
    const multiline = Boolean(node.multiline);
    if (node.isDialog) return { tag: 'div', inputType: null, role: 'dialog', atomic: false, interactive: false };
    if (Number.isInteger(node.headingLevel) && node.headingLevel >= 1) {
      const lvl = Math.min(6, Math.max(1, node.headingLevel));
      return { tag: 'h' + lvl, inputType: null, role: null, atomic: true, interactive: false };
    }
    if (ct.toLowerCase() === 'toggleswitch' || role === 'switch') {
      return { tag: 'button', inputType: null, role: 'switch', atomic: false, interactive: true };
    }
    switch (role) {
      case 'heading': return { tag: 'h2', inputType: null, role: null, atomic: true, interactive: false };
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
      case 'tabpanel': return { tag: 'div', inputType: null, role: 'tabpanel', atomic: false, interactive: false };
      case 'menu': return { tag: 'div', inputType: null, role: 'menu', atomic: false, interactive: false };
      case 'menubar': return { tag: 'div', inputType: null, role: 'menubar', atomic: false, interactive: false };
      case 'menuitem': return { tag: 'div', inputType: null, role: 'menuitem', atomic: false, interactive: true };
      case 'menuitemcheckbox': return { tag: 'div', inputType: null, role: 'menuitemcheckbox', atomic: false, interactive: true };
      case 'menuitemradio': return { tag: 'div', inputType: null, role: 'menuitemradio', atomic: false, interactive: true };
      case 'progressbar': return { tag: 'div', inputType: null, role: 'progressbar', atomic: true, interactive: false };
      case 'tree': return { tag: 'div', inputType: null, role: 'tree', atomic: false, interactive: false };
      case 'treeitem': return { tag: 'div', inputType: null, role: 'treeitem', atomic: false, interactive: true };
      case 'img': return { tag: 'div', inputType: null, role: 'img', atomic: true, interactive: false };
      case 'status': return { tag: 'div', inputType: null, role: 'status', atomic: false, interactive: false };
      case 'alert': return { tag: 'div', inputType: null, role: 'alert', atomic: false, interactive: false };
      case 'alertdialog': return { tag: 'div', inputType: null, role: 'alertdialog', atomic: false, interactive: false };
      case 'grid': return { tag: 'div', inputType: null, role: 'grid', atomic: false, interactive: false };
      case 'table': return { tag: 'div', inputType: null, role: 'table', atomic: false, interactive: false };
      case 'row': return { tag: 'div', inputType: null, role: 'row', atomic: false, interactive: true };
      case 'rowgroup': return { tag: 'div', inputType: null, role: 'rowgroup', atomic: false, interactive: false };
      case 'cell': return { tag: 'div', inputType: null, role: 'cell', atomic: false, interactive: true };
      case 'gridcell': return { tag: 'div', inputType: null, role: 'gridcell', atomic: false, interactive: true };
      case 'columnheader': return { tag: 'div', inputType: null, role: 'columnheader', atomic: false, interactive: true };
      case 'dialog': return { tag: 'div', inputType: null, role: 'dialog', atomic: false, interactive: false };
      case 'toolbar': return { tag: 'div', inputType: null, role: 'toolbar', atomic: false, interactive: false };
      case 'tooltip': return { tag: 'div', inputType: null, role: 'tooltip', atomic: false, interactive: false };
      case 'separator': return { tag: 'div', inputType: null, role: 'separator', atomic: true, interactive: false };
      case 'group': return { tag: 'div', inputType: null, role: 'group', atomic: false, interactive: false };
      case 'region': return { tag: 'div', inputType: null, role: 'region', atomic: false, interactive: false };
      case 'scrollbar': return { tag: 'div', inputType: null, role: 'scrollbar', atomic: false, interactive: true };
      case 'navigation': return { tag: 'div', inputType: null, role: 'navigation', atomic: false, interactive: false };
      case 'main': return { tag: 'div', inputType: null, role: 'main', atomic: false, interactive: false };
      case 'banner': return { tag: 'div', inputType: null, role: 'banner', atomic: false, interactive: false };
      case 'complementary': return { tag: 'div', inputType: null, role: 'complementary', atomic: false, interactive: false };
      case 'contentinfo': return { tag: 'div', inputType: null, role: 'contentinfo', atomic: false, interactive: false };
      case 'form': return { tag: 'div', inputType: null, role: 'form', atomic: false, interactive: false };
      case 'search': return { tag: 'div', inputType: null, role: 'search', atomic: false, interactive: false };
      case 'document': return { tag: 'div', inputType: null, role: 'document', atomic: false, interactive: false };
      case 'list': return { tag: 'div', inputType: null, role: 'list', atomic: false, interactive: false };
      case 'listitem': return { tag: 'div', inputType: null, role: 'listitem', atomic: false, interactive: false };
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
    const payload = Object.assign(
      {
        kind,
        nodeId,
        epoch: window.__ferrouiActionEpoch,
        seq: ++window.__ferrouiActionSeq
      },
      extra || {}
    );
    window.__ferrouiPendingActions.push(payload);
    if (window.__ferrouiPendingActions.length > 256) {
      window.__ferrouiPendingActions.splice(0, window.__ferrouiPendingActions.length - 256);
    }
    if (typeof window.__ferrouiAction === 'function') {
      try {
        window.__ferrouiAction(JSON.stringify(payload));
      } catch (_) {}
    }
  }

  function patchSelectProto(proto) {
    if (!proto) return;
    const origSelect = proto.select;
    if (typeof origSelect === 'function') {
      proto.select = function() {
        queueAction('selectAll', this, {});
        return origSelect.apply(this, arguments);
      };
    }
    const origSetSelectionRange = proto.setSelectionRange;
    if (typeof origSetSelectionRange === 'function') {
      proto.setSelectionRange = function(start, end) {
        const valLen = typeof this.value === 'string' ? this.value.length : 0;
        if (start === 0 && typeof end === 'number' && end >= valLen && valLen > 0) {
          queueAction('selectAll', this, {});
        }
        return origSetSelectionRange.apply(this, arguments);
      };
    }
  }
  patchSelectProto(typeof HTMLInputElement !== 'undefined' ? HTMLInputElement.prototype : null);
  patchSelectProto(typeof HTMLTextAreaElement !== 'undefined' ? HTMLTextAreaElement.prototype : null);
  if (typeof document.execCommand === 'function') {
    const origExecCommand = document.execCommand.bind(document);
    document.execCommand = function(cmd) {
      if (typeof cmd === 'string' && cmd.toLowerCase() === 'selectall' && document.activeElement) {
        queueAction('selectAll', document.activeElement, {});
      }
      return origExecCommand.apply(document, arguments);
    };
  }
  function maybeQueueSelectAll(el) {
    if (!el || !el.dataset || !el.dataset.ferrouiNodeId || window.__ferrouiSyncing) return;
    const isTextControl =
      el.tagName === 'TEXTAREA' ||
      (el.tagName === 'INPUT' &&
        (el.type === 'text' ||
          el.type === 'password' ||
          el.type === 'search' ||
          el.type === 'email' ||
          el.type === 'url'));
    if (!isTextControl) return;
    const val = typeof el.value === 'string' ? el.value : '';
    if (val.length === 0) return;
    try {
      if (el.selectionStart === 0 && el.selectionEnd === val.length) {
        queueAction('selectAll', el, {});
      }
    } catch (_) {}
  }
  document.addEventListener('select', function(ev) {
    maybeQueueSelectAll(ev.target);
  }, true);
  document.addEventListener('selectionchange', function() {
    maybeQueueSelectAll(document.activeElement);
  }, true);

  document.addEventListener('input', function(ev) {
    const el = ev.target;
    if (!el || !el.dataset || !el.dataset.ferrouiNodeId) return;
    if (el.tagName === 'INPUT' && (el.type === 'range' || el.type === 'number')) {
      if (el.type === 'number' && el.value === '') {
        el.__fLastRangeSent = undefined;
        queueAction('setValue', el, { value: '' });
        return;
      }
      const num = Number(el.value);
      if (Number.isFinite(num)) {
        el.__fLastRangeSent = num;
        queueAction('setRangeValue', el, { value: num });
      }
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
      if (el.value === '') return;
      const num = Number(el.value);
      if (Number.isFinite(num) && el.__fLastRangeSent !== num) {
        el.__fLastRangeSent = num;
        queueAction('setRangeValue', el, { value: num });
      }
    }
  }, true);

  document.addEventListener('click', function(ev) {
    let el = ev.target;
    while (el && el.nodeType === 1 && !(el.dataset && el.dataset.ferrouiNodeId)) {
      el = el.parentElement;
    }
    if (!el || !el.dataset || !el.dataset.ferrouiNodeId) return;
    const tag = el.tagName;
    if (tag === 'A') {
      ev.preventDefault();
    }
    if (ev.isTrusted || window.__ferrouiSyncing) return;
    const role = (el.getAttribute('role') || '').toLowerCase();
    if (tag === 'INPUT' && el.type === 'checkbox') {
      queueAction('click', el, { hint: 'toggle' });
    } else if (tag === 'INPUT' && el.type === 'radio') {
      queueAction('click', el, { hint: 'select' });
    } else if (
      role === 'switch' ||
      role === 'menuitemcheckbox' ||
      (tag === 'BUTTON' && el.hasAttribute('aria-pressed'))
    ) {
      queueAction('click', el, { hint: 'toggle' });
    } else if (role === 'combobox') {
      queueAction('click', el, { hint: el.getAttribute('aria-expanded') === 'true' ? 'collapse' : 'expand' });
    } else if (role === 'treeitem') {
      const exp = el.getAttribute('aria-expanded');
      queueAction('click', el, { hint: exp === 'true' ? 'collapse' : (exp === 'false' ? 'expand' : 'select') });
    } else if (
      role === 'option' ||
      role === 'tab' ||
      role === 'menuitemradio' ||
      role === 'row' ||
      role === 'cell' ||
      role === 'gridcell'
    ) {
      queueAction('click', el, { hint: 'select' });
    } else if (
      tag === 'BUTTON' ||
      tag === 'A' ||
      role === 'menuitem' ||
      role === 'columnheader'
    ) {
      queueAction('click', el, { hint: 'invoke' });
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

  function reconcile(title, focusedNodeId, nodes) {
    window.__ferrouiSyncing = true;
    try {
      if (!document.getElementById('ferroui-projection-style')) {
        const style = document.createElement('style');
        style.id = 'ferroui-projection-style';
        style.textContent = PROJECTION_CSS;
        (document.head || document.documentElement).appendChild(style);
      }
      let root = document.getElementById('ferroui-root');
      if (!root) {
        root = document.createElement('div');
        root.id = 'ferroui-root';
        (document.body || document.documentElement).appendChild(root);
      }
      if (typeof title === 'string' && document.title !== title) {
        document.title = title;
      }

      const byId = new Map();
      const specById = new Map();
      for (const n of nodes) {
        byId.set(n.nodeId, n);
        specById.set(n.nodeId, classify(n));
      }

      const interactiveMemo = new Map();
      function hasInteractiveDescendant(nodeId) {
        if (interactiveMemo.has(nodeId)) return interactiveMemo.get(nodeId);
        interactiveMemo.set(nodeId, false);
        const n = byId.get(nodeId);
        if (!n || !n.children) return false;
        for (const cid of n.children) {
          const cs = specById.get(cid);
          if ((cs && cs.interactive) || hasInteractiveDescendant(cid)) {
            interactiveMemo.set(nodeId, true);
            return true;
          }
        }
        return false;
      }

      const optionMemo = new Map();
      function hasOptionOrListboxDescendant(nodeId) {
        if (optionMemo.has(nodeId)) return optionMemo.get(nodeId);
        optionMemo.set(nodeId, false);
        const n = byId.get(nodeId);
        if (!n || !n.children) return false;
        for (const cid of n.children) {
          const cs = specById.get(cid);
          if ((cs && (cs.role === 'option' || cs.role === 'listbox')) || hasOptionOrListboxDescendant(cid)) {
            optionMemo.set(nodeId, true);
            return true;
          }
        }
        return false;
      }

      const textMemo = new Map();
      function collectDescendantText(nodeId) {
        if (textMemo.has(nodeId)) return textMemo.get(nodeId);
        textMemo.set(nodeId, '');
        const n = byId.get(nodeId);
        if (!n) return '';
        if (n.text && n.text.length > 0) {
          textMemo.set(nodeId, n.text);
          return n.text;
        }
        const out = [];
        for (const cid of (n.children || [])) {
          const sub = collectDescendantText(cid);
          if (sub) out.push(sub);
        }
        const joined = out.join(' ').trim();
        textMemo.set(nodeId, joined);
        return joined;
      }

      // Compute enclosing ScrollViewer/ListBox/DataGrid clip bounds for each node so items
      // scrolled outside a scroll viewport cannot steal hit-tests from elements behind them.
      const clipMemo = new Map();
      function getAncestorClip(nodeId) {
        if (clipMemo.has(nodeId)) return clipMemo.get(nodeId);
        clipMemo.set(nodeId, null);
        const n = byId.get(nodeId);
        if (!n || n.isDialog || n.controlType === 'PopupRoot' || n.controlType === 'OverlayLayer') {
          return null;
        }
        const pid = n.parentId;
        if (!pid) return null;
        const parent = byId.get(pid);
        if (!parent) return null;
        let clip = getAncestorClip(pid);
        if (SCROLL_CLIP_TYPES.has(parent.controlType || '')) {
          const pb = parent.bounds;
          if (pb && Number.isFinite(pb.x) && Number.isFinite(pb.y) && Number.isFinite(pb.width) && Number.isFinite(pb.height) && pb.width > 0 && pb.height > 0) {
            const px1 = pb.x;
            const py1 = pb.y;
            const px2 = pb.x + pb.width;
            const py2 = pb.y + pb.height;
            if (clip) {
              clip = {
                x1: Math.max(clip.x1, px1),
                y1: Math.max(clip.y1, py1),
                x2: Math.min(clip.x2, px2),
                y2: Math.min(clip.y2, py2)
              };
            } else {
              clip = { x1: px1, y1: py1, x2: px2, y2: py2 };
            }
          }
        }
        clipMemo.set(nodeId, clip);
        return clip;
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
          if (!skipped.has(cid)) {
            skipped.add(cid);
            markSkippedDescendants(cid);
          }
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
      const usedIds = new Set(['ferroui-root', 'ferroui-projection-style']);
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
        if (n.testId && !usedIds.has(n.testId)) {
          usedIds.add(n.testId);
          if (el.id !== n.testId) el.id = n.testId;
        } else if (el.id) {
          el.removeAttribute('id');
        }
        const classStr = Array.isArray(n.classes) && n.classes.length > 0 ? n.classes.join(' ') : '';
        if (el.className !== classStr) el.className = classStr;

        setOrRemove(el, 'role', spec.role);
        let ariaLabel = n.accessibleName || null;
        if (!ariaLabel && spec.tag === 'input' && (spec.inputType === 'checkbox' || spec.inputType === 'radio')) {
          ariaLabel = n.text || collectDescendantText(n.nodeId) || null;
        }
        setOrRemove(el, 'aria-label', ariaLabel);
        setOrRemove(el, 'aria-description', n.description || null);
        setOrRemove(el, 'title', n.description || null);
        setOrRemove(el, 'aria-checked', n.checked || null);
        setOrRemove(el, 'aria-pressed', n.pressed || null);
        setOrRemove(el, 'aria-expanded', n.expanded === true ? 'true' : (n.expanded === false ? 'false' : null));
        setOrRemove(el, 'aria-selected', n.selected === true ? 'true' : (n.selected === false ? 'false' : null));
        setOrRemove(el, 'aria-disabled', n.enabled === false ? 'true' : null);
        setOrRemove(el, 'aria-readonly', n.readOnly === true ? 'true' : null);
        setOrRemove(el, 'aria-required', n.required === true ? 'true' : null);
        let hasPopup = n.hasPopup;
        if (hasPopup === true || hasPopup === 'true') {
          hasPopup = spec.role === 'combobox' ? 'listbox' : 'menu';
        } else if (!hasPopup && spec.role === 'combobox') {
          hasPopup = 'listbox';
        }
        setOrRemove(el, 'aria-haspopup', hasPopup || null);
        setOrRemove(el, 'aria-multiselectable', n.multiselectable === true ? 'true' : null);
        setOrRemove(el, 'aria-orientation', n.orientation || null);
        setOrRemove(el, 'aria-modal', n.isDialog === true ? 'true' : null);
        setOrRemove(el, 'aria-placeholder', n.placeholder || null);
        setOrRemove(el, 'aria-valuemin', n.rangeMin !== null && n.rangeMin !== undefined ? n.rangeMin : null);
        setOrRemove(el, 'aria-valuemax', n.rangeMax !== null && n.rangeMax !== undefined ? n.rangeMax : null);
        setOrRemove(el, 'aria-valuenow', n.rangeValue !== null && n.rangeValue !== undefined ? n.rangeValue : null);

        if (spec.tag === 'input' || spec.tag === 'textarea' || spec.tag === 'button') {
          el.disabled = n.enabled === false;
        }
        if (spec.tag === 'input' || spec.tag === 'textarea') {
          el.required = Boolean(n.required);
        }
        if (spec.tag === 'input' && (spec.inputType === 'checkbox' || spec.inputType === 'radio')) {
          el.checked = n.checked === 'true' || n.selected === true;
          el.indeterminate = n.checked === 'mixed';
        } else if (spec.tag === 'input' && (spec.inputType === 'range' || spec.inputType === 'number')) {
          if (n.rangeMin !== null && n.rangeMin !== undefined) el.min = String(n.rangeMin);
          else if (el.min) el.removeAttribute('min');
          if (n.rangeMax !== null && n.rangeMax !== undefined) el.max = String(n.rangeMax);
          else if (el.max) el.removeAttribute('max');
          el.step = (n.rangeStep && n.rangeStep > 0) ? String(n.rangeStep) : 'any';
          if (spec.inputType === 'number') el.readOnly = Boolean(n.readOnly);
          if (n.rangeValue !== null && n.rangeValue !== undefined) {
            const rv = String(n.rangeValue);
            if (el.value !== rv) {
              el.value = rv;
              el.__fLastRangeSent = undefined;
            }
          }
        } else if (spec.tag === 'input' || spec.tag === 'textarea') {
          if (spec.inputType === 'password') {
            // Non-empty passwords are redacted (`value` omitted) in FerroUI.getSnapshot;
            // preserve the client-entered value and only apply explicit clears (`value === ''`).
            if (n.value !== null && n.value !== undefined) {
              const val = String(n.value);
              if (el.value !== val) el.value = val;
            }
          } else {
            const val = n.value !== null && n.value !== undefined ? String(n.value) : (n.text || '');
            if (el.value !== val) el.value = val;
          }
          el.readOnly = Boolean(n.readOnly);
          if (n.placeholder) el.placeholder = n.placeholder;
          else if (el.placeholder) el.removeAttribute('placeholder');
        } else if (spec.atomic || flattenedInteractive.has(n.nodeId)) {
          const txt = (n.text !== null && n.text !== undefined && n.text !== '')
            ? String(n.text)
            : ((n.value !== null && n.value !== undefined && n.value !== '')
              ? String(n.value)
              : (n.accessibleName || collectDescendantText(n.nodeId) || ''));
          if (el.textContent !== txt) el.textContent = txt;
        } else if (spec.interactive && (!n.children || n.children.length === 0)) {
          const txt = (n.text !== null && n.text !== undefined && n.text !== '')
            ? String(n.text)
            : ((n.value !== null && n.value !== undefined && n.value !== '')
              ? String(n.value)
              : (n.accessibleName || ''));
          if (el.textContent !== txt) el.textContent = txt;
        } else {
          // Element is a non-atomic container: clear any stale direct text nodes left behind
          // from an earlier flattened snapshot (e.g. ComboBox expanding inline options).
          for (let ch = el.firstChild; ch; ) {
            const nextCh = ch.nextSibling;
            if (ch.nodeType === 3) el.removeChild(ch);
            ch = nextCh;
          }
        }

        if (spec.tag === 'div' || spec.tag === 'span' || /^h[1-6]$/.test(spec.tag)) {
          if (n.focusable) {
            if (el.tabIndex < 0) el.tabIndex = 0;
          } else if (el.hasAttribute('tabindex')) {
            el.removeAttribute('tabindex');
          }
        }

        const b = n.bounds || { x: 0, y: 0, width: 0, height: 0 };
        let bx = Number.isFinite(b.x) ? b.x : 0;
        let by = Number.isFinite(b.y) ? b.y : 0;
        let bw = Number.isFinite(b.width) ? Math.max(0, b.width) : 0;
        let bh = Number.isFinite(b.height) ? Math.max(0, b.height) : 0;
        let fullyClipped = false;
        const clip = getAncestorClip(n.nodeId);
        if (clip && bw > 0 && bh > 0) {
          const ix1 = Math.max(bx, clip.x1);
          const iy1 = Math.max(by, clip.y1);
          const ix2 = Math.min(bx + bw, clip.x2);
          const iy2 = Math.min(by + bh, clip.y2);
          if (ix2 <= ix1 || iy2 <= iy1) {
            fullyClipped = true;
          } else {
            bx = ix1;
            by = iy1;
            bw = ix2 - ix1;
            bh = iy2 - iy1;
          }
        }
        const displayVal = (n.visible === false) ? 'none' : 'block';
        const opacityVal = String(n.opacity !== null && n.opacity !== undefined ? n.opacity : 1);
        let zIndexVal = 'auto';
        if (n.isDialog) {
          zIndexVal = String(Math.max(5000, n.zIndex || 0));
        } else if (n.controlType === 'PopupRoot' || n.controlType === 'OverlayLayer') {
          zIndexVal = String(Math.max(4000, n.zIndex || 0));
        } else if (n.zIndex && n.zIndex !== 0) {
          zIndexVal = String(n.zIndex);
        } else if (spec.interactive && (spec.atomic || flattenedInteractive.has(n.nodeId))) {
          zIndexVal = '1';
        }
        const pointerVal = (!fullyClipped && spec.interactive && n.visible !== false && n.isHitTestVisible !== false) ? 'auto' : 'none';
        const styleKey = bx + '|' + by + '|' + bw + '|' + bh + '|' + displayVal + '|' + opacityVal + '|' + zIndexVal + '|' + pointerVal;
        if (el.__fStyleKey !== styleKey) {
          el.__fStyleKey = styleKey;
          const st = el.style;
          st.position = 'fixed';
          st.left = bx + 'px';
          st.top = by + 'px';
          st.width = bw + 'px';
          st.height = bh + 'px';
          st.display = displayVal;
          st.opacity = opacityVal;
          st.zIndex = zIndexVal;
          st.pointerEvents = pointerVal;
        }
      }

      // Remove detached nodes.
      for (const [id, el] of Array.from(domMap.entries())) {
        if (!liveIds.has(id)) {
          if (el.parentNode) el.parentNode.removeChild(el);
          domMap.delete(id);
        }
      }

      // Reconcile parent-child hierarchy and exact sibling ordering in pre-order.
      const parentCursor = new Map();
      for (const n of nodes) {
        if (!liveIds.has(n.nodeId)) continue;
        const el = domMap.get(n.nodeId);
        let pid = n.parentId;
        const seenParents = new Set([n.nodeId]);
        while (pid && !liveIds.has(pid)) {
          if (seenParents.has(pid)) {
            pid = null;
            break;
          }
          seenParents.add(pid);
          const pNode = byId.get(pid);
          pid = pNode ? pNode.parentId : null;
        }
        const parentEl = (pid && liveIds.has(pid)) ? domMap.get(pid) : root;
        if (!parentEl || !el || parentEl === el) continue;
        const idx = parentCursor.get(parentEl) || 0;
        const existing = parentEl.childNodes[idx] || null;
        if (existing !== el) {
          parentEl.insertBefore(el, existing);
        }
        parentCursor.set(parentEl, idx + 1);
      }

      // Sync keyboard focus (walking up to nearest projected ancestor if focused node was a
      // skipped template child, or blurring when FerroUI clears focus).
      let targetFocusId = focusedNodeId;
      const seenFocus = new Set();
      while (targetFocusId && !domMap.has(targetFocusId)) {
        if (seenFocus.has(targetFocusId)) {
          targetFocusId = null;
          break;
        }
        seenFocus.add(targetFocusId);
        const fNode = byId.get(targetFocusId);
        targetFocusId = fNode ? fNode.parentId : null;
      }
      if (targetFocusId && domMap.has(targetFocusId)) {
        const focusEl = domMap.get(targetFocusId);
        if (document.activeElement !== focusEl && typeof focusEl.focus === 'function') {
          focusEl.focus({ preventScroll: true });
        }
      } else if (document.activeElement && root.contains(document.activeElement) && typeof document.activeElement.blur === 'function') {
        document.activeElement.blur();
      }
      return liveIds.size;
    } finally {
      window.__ferrouiSyncing = false;
    }
  }

  window.__ferrouiProject = function(snapshot) {
    const nodes = snapshot.nodes || [];
    const snapMap = window.__ferrouiSnapshotNodes;
    snapMap.clear();
    for (const n of nodes) {
      snapMap.set(n.nodeId, n);
    }
    return reconcile(snapshot.title !== undefined ? snapshot.title : '', snapshot.focusedNodeId || null, nodes);
  };

  window.__ferrouiApplyDelta = function(delta) {
    const snapMap = window.__ferrouiSnapshotNodes;
    const order = delta.order || [];
    const upsert = delta.upsert || [];
    if (snapMap.size === 0 && order.length > upsert.length) {
      return false;
    }
    for (const id of (delta.remove || [])) {
      snapMap.delete(id);
    }
    for (const n of upsert) {
      snapMap.set(n.nodeId, n);
    }
    const ordered = [];
    for (const id of order) {
      const n = snapMap.get(id);
      if (!n) return false;
      ordered.push(n);
    }
    return reconcile(delta.title !== undefined ? delta.title : '', delta.focusedNodeId || null, ordered);
  };
})();
"#;
