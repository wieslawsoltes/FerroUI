//! Cross-platform client drivers: TCP (Desktop/Android/iOS), native Rust Browser CDP (WebSocket +
//! static site server), Android ADB bridge, and iOS Simulator `simctl` bridge.

use crate::annotation::ImageBuffer;
use crate::error::{AutomationError, Result};
use crate::protocol::{Command, WireRequest, WireResponse};
use base64::Engine;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command as ProcessCommand, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// Common transport abstraction implemented by every platform driver (`HeadlessDriver`, `TcpDriver`,
/// `BrowserCdpDriver`, `AndroidAdbDriver`, `IosSimDriver`).
pub trait AutomationDriver {
    /// Human-readable driver identifier (e.g., `"headless"`, `"tcp"`, `"browser-cdp"`, `"android-adb"`, `"ios-sim"`).
    fn driver_name(&self) -> &str;

    /// Sends one automation [`Command`] and returns its JSON payload.
    fn send(&mut self, command: Command) -> Result<Value>;

    /// Pumps the event loop / yields briefly between UI operations.
    fn pump(&mut self) {
        thread::sleep(Duration::from_millis(16));
    }

    /// Captures a platform/OS-level screenshot as raw PNG bytes without unnecessary decode/re-encode.
    fn capture_screenshot_png(
        &mut self,
        window_id: Option<crate::protocol::NodeId>,
        scale: f64,
    ) -> Result<Vec<u8>> {
        let value = self.send(Command::Screenshot {
            window_id,
            node_id: None,
            scale,
        })?;
        decode_screenshot_png_bytes(&value)
    }

    /// Captures a platform/OS-level screenshot (Chrome compositor, Android `screencap`, iOS `simctl`,
    /// or falls back to in-app `Command::Screenshot`).
    fn capture_screenshot(&mut self, scale: f64) -> Result<ImageBuffer> {
        let bytes = self.capture_screenshot_png(None, scale)?;
        ImageBuffer::from_png(&bytes)
    }
}

pub(crate) fn decode_screenshot_png_bytes(value: &Value) -> Result<Vec<u8>> {
    let b64 = value["png_base64"]
        .as_str()
        .ok_or_else(|| AutomationError::protocol("screenshot response missing png_base64"))?;
    base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|e| AutomationError::protocol(format!("invalid screenshot base64: {e}")))
}

pub(crate) fn decode_screenshot_payload(value: &Value) -> Result<ImageBuffer> {
    let bytes = decode_screenshot_png_bytes(value)?;
    ImageBuffer::from_png(&bytes)
}

struct ChildCleanupGuard(Option<Child>);
impl ChildCleanupGuard {
    fn new(child: Child) -> Self {
        Self(Some(child))
    }
    fn as_mut(&mut self) -> Option<&mut Child> {
        self.0.as_mut()
    }
    fn disarm(mut self) -> Child {
        self.0.take().expect("child guard still armed")
    }
}
impl Drop for ChildCleanupGuard {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

struct TempDirGuard(Option<PathBuf>);
impl TempDirGuard {
    fn new(path: PathBuf) -> Self {
        Self(Some(path))
    }
    fn path(&self) -> &Path {
        self.0.as_deref().expect("temp dir guard still armed")
    }
    fn disarm(mut self) -> PathBuf {
        self.0.take().expect("temp dir guard still armed")
    }
}
impl Drop for TempDirGuard {
    fn drop(&mut self) {
        if let Some(dir) = self.0.take() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

// =================================================================================================
// TcpDriver (Desktop macOS/Windows/Linux + Mobile loopback)
// =================================================================================================

/// Out-of-process driver communicating over loopback NDJSON TCP with an `AutomationServer`.
pub struct TcpDriver {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
    addr: String,
    token: Option<String>,
    next_id: u64,
    child: Option<Child>,
    label: String,
    stderr_log: Arc<Mutex<Vec<String>>>,
}

/// Configuration for launching a desktop FerroUI executable with its built-in automation server.
#[derive(Clone, Debug)]
pub struct LaunchConfig {
    pub executable: PathBuf,
    pub args: Vec<String>,
    pub env: HashMap<String, String>,
    pub startup_timeout: Duration,
    pub working_dir: Option<PathBuf>,
}

impl LaunchConfig {
    pub fn new(executable: impl Into<PathBuf>) -> Self {
        Self {
            executable: executable.into(),
            args: Vec::new(),
            env: HashMap::new(),
            startup_timeout: Duration::from_secs(45),
            working_dir: None,
        }
    }

    pub fn arg(mut self, arg: impl Into<String>) -> Self {
        self.args.push(arg.into());
        self
    }

    pub fn env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.insert(key.into(), value.into());
        self
    }

    pub fn startup_timeout(mut self, timeout: Duration) -> Self {
        self.startup_timeout = timeout;
        self
    }

    pub fn working_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.working_dir = Some(dir.into());
        self
    }
}

impl TcpDriver {
    /// Connects to an already-running `AutomationServer` at `addr` (e.g., `"127.0.0.1:9333"`).
    pub fn connect(addr: impl AsRef<str>, token: Option<String>) -> Result<Self> {
        let addr_str = addr.as_ref();
        let stream = TcpStream::connect(addr_str)
            .map_err(|e| AutomationError::transport(format!("failed to connect to {addr_str}: {e}")))?;
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_nodelay(true);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(60)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
        let writer = stream
            .try_clone()
            .map_err(|e| AutomationError::transport(format!("tcp clone failed: {e}")))?;
        Ok(Self {
            reader: BufReader::new(stream),
            writer,
            addr: addr_str.to_owned(),
            token,
            next_id: 1,
            child: None,
            label: format!("tcp({addr_str})"),
            stderr_log: Arc::new(Mutex::new(Vec::new())),
        })
    }

    /// Loopback TCP address (`host:port`) this driver is connected to.
    pub fn addr(&self) -> &str {
        &self.addr
    }

    /// Optional bearer token used for authenticating with the automation server.
    pub fn token(&self) -> Option<&str> {
        self.token.as_deref()
    }

    /// Launches a FerroUI application with `FERROUI_AUTOMATION_PORT=0`, waits for it to announce
    /// `FERROUI_AUTOMATION_ADDR=<host:port>` (and optional `FERROUI_AUTOMATION_TOKEN=<hex>`),
    /// and connects automatically. The child process is terminated cleanly on `Drop`.
    pub fn launch(config: LaunchConfig) -> Result<Self> {
        let mut cmd = ProcessCommand::new(&config.executable);
        cmd.args(&config.args)
            .env("FERROUI_AUTOMATION_PORT", "0")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(dir) = &config.working_dir {
            cmd.current_dir(dir);
        }
        for (k, v) in &config.env {
            cmd.env(k, v);
        }
        let mut child_guard = ChildCleanupGuard::new(cmd.spawn().map_err(|e| {
            AutomationError::transport(format!(
                "failed to spawn {}: {e}",
                config.executable.display()
            ))
        })?);

        let discovered_addr: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let discovered_token: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let logs: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));

        if let Some(stdout) = child_guard.as_mut().and_then(|c| c.stdout.take()) {
            spawn_log_scanner(
                stdout,
                discovered_addr.clone(),
                discovered_token.clone(),
                logs.clone(),
            );
        }
        if let Some(stderr) = child_guard.as_mut().and_then(|c| c.stderr.take()) {
            spawn_log_scanner(
                stderr,
                discovered_addr.clone(),
                discovered_token.clone(),
                logs.clone(),
            );
        }

        let started = Instant::now();
        let addr = loop {
            if let Some(found) = discovered_addr
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone()
            {
                break found;
            }
            if let Some(Ok(Some(status))) = child_guard.as_mut().map(Child::try_wait) {
                let tail = logs
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .iter()
                    .rev()
                    .take(20)
                    .cloned()
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect::<Vec<_>>()
                    .join("\n");
                return Err(AutomationError::transport(format!(
                    "launched process exited early ({status}) before automation endpoint became ready:\n{tail}"
                )));
            }
            if started.elapsed() >= config.startup_timeout {
                let tail = logs
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .join("\n");
                return Err(AutomationError::timeout(format!(
                    "timed out waiting for FERROUI_AUTOMATION_ADDR from {}:\n{tail}",
                    config.executable.display()
                )));
            }
            thread::sleep(Duration::from_millis(10));
        };

        // Wait briefly for the auto-generated FERROUI_AUTOMATION_TOKEN line unless auth is
        // explicitly disabled via FERROUI_AUTOMATION_NO_AUTH.
        let is_truthy = |v: &str| {
            matches!(
                v.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        };
        let no_auth = config
            .env
            .get("FERROUI_AUTOMATION_NO_AUTH")
            .is_some_and(|v| is_truthy(v))
            || std::env::var("FERROUI_AUTOMATION_NO_AUTH")
                .ok()
                .is_some_and(|v| is_truthy(&v));
        if !no_auth
            && discovered_token
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .is_none()
        {
            for _ in 0..400 {
                if discovered_token
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .is_some()
                {
                    break;
                }
                thread::sleep(Duration::from_millis(5));
            }
        }
        let token = discovered_token
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .or_else(|| config.env.get("FERROUI_AUTOMATION_TOKEN").cloned())
            .or_else(|| {
                std::env::var("FERROUI_AUTOMATION_TOKEN")
                    .ok()
                    .filter(|s| !s.trim().is_empty())
            });

        let mut driver = Self::connect(&addr, token)?;
        driver.child = Some(child_guard.disarm());
        driver.stderr_log = logs;
        driver.label = format!("desktop-tcp({addr})");
        // Verify ping responds cleanly (if it fails, `driver` Drop terminates `child`).
        let _ = driver.send(Command::Ping)?;
        Ok(driver)
    }

    /// Returns captured process stdout/stderr lines.
    pub fn process_logs(&self) -> Vec<String> {
        self.stderr_log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

impl Drop for TcpDriver {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl AutomationDriver for TcpDriver {
    fn driver_name(&self) -> &str {
        &self.label
    }

    fn send(&mut self, command: Command) -> Result<Value> {
        let id = self.next_id;
        self.next_id += 1;
        let req = WireRequest {
            id,
            token: self.token.clone(),
            command,
        };
        let encoded = serde_json::to_string(&req)?;
        self.writer
            .write_all(encoded.as_bytes())
            .and_then(|_| self.writer.write_all(b"\n"))
            .and_then(|_| self.writer.flush())
            .map_err(|e| AutomationError::transport(format!("tcp write failed: {e}")))?;

        let mut line = String::new();
        let n = self
            .reader
            .read_line(&mut line)
            .map_err(|e| AutomationError::transport(format!("tcp read failed: {e}")))?;
        if n == 0 {
            return Err(AutomationError::transport("automation server closed connection"));
        }
        let resp: WireResponse = serde_json::from_str(line.trim())?;
        if resp.ok {
            Ok(resp.result.unwrap_or(Value::Null))
        } else {
            Err(AutomationError::protocol(
                resp.error.unwrap_or_else(|| "unknown host error".to_owned()),
            ))
        }
    }
}

fn spawn_log_scanner<R: Read + Send + 'static>(
    reader: R,
    addr_slot: Arc<Mutex<Option<String>>>,
    token_slot: Arc<Mutex<Option<String>>>,
    logs: Arc<Mutex<Vec<String>>>,
) {
    let _ = thread::Builder::new()
        .name("FerroUI Log Scan".to_owned())
        .spawn(move || {
            let buf = BufReader::new(reader);
            for line in buf.lines().map_while(std::result::Result::ok) {
                if let Some(rest) = line.split("FERROUI_AUTOMATION_ADDR=").nth(1) {
                    let val = rest.split_whitespace().next().unwrap_or("").trim();
                    if !val.is_empty() {
                        *addr_slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(val.to_owned());
                    }
                }
                if let Some(rest) = line.split("FERROUI_AUTOMATION_TOKEN=").nth(1) {
                    let val = rest.split_whitespace().next().unwrap_or("").trim();
                    if !val.is_empty() {
                        *token_slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(val.to_owned());
                    }
                }
                let mut guard = logs.lock().unwrap_or_else(|e| e.into_inner());
                if guard.len() > 200 {
                    guard.remove(0);
                }
                guard.push(line);
            }
        });
}

// =================================================================================================
// BrowserCdpDriver (Pure Rust Chrome DevTools Protocol + Embedded Static Site Server)
// =================================================================================================

/// Configuration for launching Chrome/Chromium against a built FerroUI WASM site.
#[derive(Clone, Debug)]
pub struct BrowserLaunchConfig {
    /// Directory containing `index.html` and the built `.wasm` / `.js` files.
    pub site_dir: PathBuf,
    /// Optional query string (e.g., `"?RenderingMode=WebGL2"` or `"?RenderingMode=Software2D"`).
    pub query: String,
    /// Optional path to Chrome/Chromium executable (auto-detected if `None`).
    pub browser_executable: Option<PathBuf>,
    /// Initial viewport width in CSS pixels.
    pub width: u32,
    /// Initial viewport height in CSS pixels.
    pub height: u32,
    /// Run Chrome in headless mode (`--headless=new`).
    pub headless: bool,
    /// Serve Cross-Origin-Opener-Policy / Cross-Origin-Embedder-Policy headers (for threaded WASM).
    pub cross_origin_isolated: bool,
    /// Startup timeout waiting for `window.ferroui.automation`.
    pub startup_timeout: Duration,
}

impl BrowserLaunchConfig {
    pub fn new(site_dir: impl Into<PathBuf>) -> Self {
        Self {
            site_dir: site_dir.into(),
            query: String::new(),
            browser_executable: None,
            width: 1280,
            height: 800,
            headless: true,
            cross_origin_isolated: false,
            startup_timeout: Duration::from_secs(90),
        }
    }

    pub fn query(mut self, q: impl Into<String>) -> Self {
        self.query = q.into();
        self
    }

    pub fn viewport(mut self, width: u32, height: u32) -> Self {
        self.width = width;
        self.height = height;
        self
    }

    pub fn headless(mut self, headless: bool) -> Self {
        self.headless = headless;
        self
    }

    pub fn chrome(mut self, executable: impl Into<PathBuf>) -> Self {
        self.browser_executable = Some(executable.into());
        self
    }

    pub fn startup_timeout(mut self, timeout: Duration) -> Self {
        self.startup_timeout = timeout;
        self
    }
}

/// Shared Chrome DevTools Protocol WebSocket client usable by both [`BrowserCdpDriver`] and
/// [`crate::os::browser::BrowserCdpOsBackend`].
pub struct CdpConnection {
    ws: tungstenite::WebSocket<tungstenite::stream::MaybeTlsStream<TcpStream>>,
    next_cdp_id: u64,
    console_errors: Vec<String>,
}

impl CdpConnection {
    /// Sends a raw Chrome DevTools Protocol command and waits for its matching response.
    pub fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        let id = self.next_cdp_id;
        self.next_cdp_id += 1;
        let payload = json!({ "id": id, "method": method, "params": params });
        self.ws
            .send(tungstenite::Message::Text(payload.to_string().into()))
            .map_err(|e| AutomationError::transport(format!("CDP send failed: {e}")))?;

        loop {
            let msg = self
                .ws
                .read()
                .map_err(|e| AutomationError::transport(format!("CDP read failed: {e}")))?;
            let text = match msg {
                tungstenite::Message::Text(t) => t.to_string(),
                tungstenite::Message::Ping(_) => {
                    // tungstenite automatically queues Pong on Ping; just flush.
                    let _ = self.ws.flush();
                    continue;
                }
                tungstenite::Message::Close(_) => {
                    return Err(AutomationError::transport("CDP WebSocket closed"));
                }
                _ => continue,
            };
            let val: Value = serde_json::from_str(&text)?;
            if val.get("id").and_then(Value::as_u64) == Some(id) {
                if let Some(err) = val.get("error") {
                    return Err(AutomationError::protocol(format!("CDP {method}: {err}")));
                }
                return Ok(val.get("result").cloned().unwrap_or(Value::Null));
            }
            if val.get("method").and_then(Value::as_str) == Some("Runtime.exceptionThrown")
                && self.console_errors.len() < 256
            {
                self.console_errors.push(val.to_string());
            }
        }
    }

    /// Evaluates a JavaScript expression in the browser page and returns its JSON value.
    pub fn eval(&mut self, expression: &str) -> Result<Value> {
        let res = self.call(
            "Runtime.evaluate",
            json!({ "expression": expression, "returnByValue": true }),
        )?;
        if let Some(exc) = res.get("exceptionDetails") {
            return Err(AutomationError::protocol(format!("JS exception: {exc}")));
        }
        Ok(res["result"]["value"].clone())
    }

    pub fn close(&mut self) {
        let _ = self.ws.close(None);
    }

    pub fn console_errors(&self) -> &[String] {
        &self.console_errors
    }
}

/// Pure-Rust Chrome DevTools Protocol driver driving a live FerroUI WebAssembly site inside real
/// Chrome/Chromium via `window.ferroui.automation` plus real Chrome compositor screenshots and CDP input.
pub struct BrowserCdpDriver {
    cdp: Arc<Mutex<CdpConnection>>,
    viewport_width: u32,
    viewport_height: u32,
    next_wire_id: u64,
    chrome_child: Option<Child>,
    user_data_dir: Option<PathBuf>,
    server_stop: Arc<AtomicBool>,
}

impl BrowserCdpDriver {
    /// Starts an embedded static HTTP server for `config.site_dir`, launches Chrome with remote
    /// debugging enabled, navigates to the app, and waits until `window.ferroui.automation` is ready.
    pub fn launch(config: BrowserLaunchConfig) -> Result<Self> {
        let chrome = config
            .browser_executable
            .clone()
            .or_else(find_chrome_executable)
            .ok_or_else(|| {
                AutomationError::unsupported(
                    "Chrome/Chromium executable not found; set FERROUI_CHROME, CHROME_PATH, CHROME, or BrowserLaunchConfig::browser_executable",
                )
            })?;

        let (site_addr, server_stop) =
            start_static_server(config.site_dir.clone(), config.cross_origin_isolated)?;
        struct StopGuard(Option<Arc<AtomicBool>>);
        impl Drop for StopGuard {
            fn drop(&mut self) {
                if let Some(flag) = self.0.take() {
                    flag.store(true, Ordering::Release);
                }
            }
        }
        let mut stop_guard = StopGuard(Some(server_stop.clone()));
        let debug_port = pick_free_port()?;
        let user_data_dir = TempDirGuard::new(create_secure_temp_dir("ferroui-auto-chrome")?);

        let mut cmd = ProcessCommand::new(&chrome);
        if config.headless {
            cmd.arg("--headless=new");
        }
        cmd.args([
            &format!("--remote-debugging-port={debug_port}"),
            &format!("--user-data-dir={}", user_data_dir.path().display()),
            &format!("--window-size={},{}", config.width, config.height),
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-background-timer-throttling",
            "--disable-renderer-backgrounding",
            "--disable-backgrounding-occluded-windows",
            "--enable-unsafe-swiftshader",
            "--disable-gpu-sandbox",
            "about:blank",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null());

        #[cfg(target_os = "linux")]
        {
            cmd.arg("--no-sandbox");
            cmd.arg("--disable-dev-shm-usage");
        }

        let mut child_guard = ChildCleanupGuard::new(cmd.spawn().map_err(|e| {
            AutomationError::transport(format!("failed to launch Chrome {}: {e}", chrome.display()))
        })?);

        let ws_url = wait_for_cdp_page_ws(debug_port, Duration::from_secs(20), child_guard.as_mut())?;
        let (ws, _) = tungstenite::connect(&ws_url).map_err(|e| {
            AutomationError::transport(format!("CDP WebSocket connect to {ws_url} failed: {e}"))
        })?;
        if let tungstenite::stream::MaybeTlsStream::Plain(tcp) = ws.get_ref() {
            let _ = tcp.set_nodelay(true);
            let _ = tcp.set_read_timeout(Some(Duration::from_secs(30)));
            let _ = tcp.set_write_timeout(Some(Duration::from_secs(30)));
        }

        let mut driver = Self {
            cdp: Arc::new(Mutex::new(CdpConnection {
                ws,
                next_cdp_id: 1,
                console_errors: Vec::new(),
            })),
            viewport_width: config.width,
            viewport_height: config.height,
            next_wire_id: 1,
            chrome_child: Some(child_guard.disarm()),
            user_data_dir: Some(user_data_dir.disarm()),
            server_stop: stop_guard.0.take().expect("stop guard armed"),
        };

        driver.cdp_call("Page.enable", json!({}))?;
        driver.cdp_call("Runtime.enable", json!({}))?;
        driver.cdp_call(
            "Emulation.setDeviceMetricsOverride",
            json!({
                "width": config.width,
                "height": config.height,
                "deviceScaleFactor": 1,
                "mobile": false
            }),
        )?;

        let url = format!("http://{site_addr}/index.html{}", config.query);
        driver.cdp_call("Page.navigate", json!({ "url": url }))?;

        // Wait until `window.ferroui && window.ferroui.automation` is installed and has a window.
        let started = Instant::now();
        loop {
            if let Ok(val) = driver.cdp_eval("Boolean(window.ferroui && window.ferroui.automation)") {
                if val.as_bool() == Some(true) {
                    if let Ok(wins) = driver.send(Command::ListWindows) {
                        if wins.as_array().is_some_and(|a| !a.is_empty()) {
                            break;
                        }
                    }
                }
            }
            if started.elapsed() >= config.startup_timeout {
                let errs = driver.console_errors();
                return Err(AutomationError::timeout(format!(
                    "timed out waiting for window.ferroui.automation at {url}; console errors: {errs:?}"
                )));
            }
            thread::sleep(Duration::from_millis(50));
        }

        Ok(driver)
    }

    /// Sends a raw Chrome DevTools Protocol command to the browser page.
    pub fn cdp_call(&mut self, method: &str, params: Value) -> Result<Value> {
        self.cdp
            .lock()
            .map_err(|_| AutomationError::transport("CDP connection mutex poisoned"))?
            .call(method, params)
    }

    /// Evaluates a JavaScript expression in the browser page and returns its JSON value.
    pub fn cdp_eval(&mut self, expression: &str) -> Result<Value> {
        self.cdp
            .lock()
            .map_err(|_| AutomationError::transport("CDP connection mutex poisoned"))?
            .eval(expression)
    }

    /// Returns the configured browser viewport dimensions `(width, height)` in CSS DIPs.
    pub fn viewport_size(&self) -> (u32, u32) {
        (self.viewport_width, self.viewport_height)
    }

    /// Returns any uncaught browser JavaScript exceptions observed so far.
    pub fn console_errors(&self) -> Vec<String> {
        self.cdp
            .lock()
            .map(|c| c.console_errors().to_vec())
            .unwrap_or_default()
    }

    /// Returns a cloneable browser-native OS/compositor input backend backed by Chrome DevTools
    /// Protocol (`Input.dispatchMouseEvent`, `Input.dispatchKeyEvent`, `Input.insertText`,
    /// `Input.dispatchTouchEvent`, and `Page.captureScreenshot`).
    #[cfg(feature = "os")]
    pub fn os_backend(&self) -> crate::os::browser::BrowserCdpOsBackend {
        crate::os::browser::BrowserCdpOsBackend::new(
            self.cdp.clone(),
            self.viewport_width,
            self.viewport_height,
        )
    }
}

impl Drop for BrowserCdpDriver {
    fn drop(&mut self) {
        self.server_stop.store(true, Ordering::Release);
        if let Ok(mut conn) = self.cdp.lock() {
            conn.close();
        }
        if let Some(mut child) = self.chrome_child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(dir) = self.user_data_dir.take() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

impl AutomationDriver for BrowserCdpDriver {
    fn driver_name(&self) -> &str {
        "browser-cdp"
    }

    fn send(&mut self, command: Command) -> Result<Value> {
        let id = self.next_wire_id;
        self.next_wire_id += 1;
        let req = WireRequest {
            id,
            token: None,
            command,
        };
        let req_json = serde_json::to_string(&req)?;
        let expr = format!(
            "window.ferroui.automation.handle({})",
            serde_json::to_string(&req_json)?
        );
        let resp_val = self.cdp_eval(&expr)?;
        let resp: WireResponse = serde_json::from_value(resp_val)?;
        if resp.ok {
            Ok(resp.result.unwrap_or(Value::Null))
        } else {
            Err(AutomationError::protocol(
                resp.error.unwrap_or_else(|| "browser bridge error".to_owned()),
            ))
        }
    }

    fn capture_screenshot_png(
        &mut self,
        _window_id: Option<crate::protocol::NodeId>,
        _scale: f64,
    ) -> Result<Vec<u8>> {
        let res = self.cdp_call("Page.captureScreenshot", json!({ "format": "png" }))?;
        let b64 = res["data"]
            .as_str()
            .ok_or_else(|| AutomationError::protocol("CDP Page.captureScreenshot returned no data"))?;
        base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|e| AutomationError::protocol(format!("invalid CDP screenshot base64: {e}")))
    }

    fn capture_screenshot(&mut self, scale: f64) -> Result<ImageBuffer> {
        let bytes = self.capture_screenshot_png(None, scale)?;
        ImageBuffer::from_png(&bytes)
    }
}

pub(crate) fn pick_free_port() -> Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    Ok(listener.local_addr()?.port())
}

pub(crate) fn find_chrome_executable() -> Option<PathBuf> {
    for env_key in ["FERROUI_CHROME", "CHROME_PATH", "CHROME"] {
        if let Ok(env_path) = std::env::var(env_key) {
            let trimmed = env_path.trim();
            if !trimmed.is_empty() {
                let p = PathBuf::from(trimmed);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    let mut candidates: Vec<PathBuf> = [
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
        "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
        "/usr/bin/google-chrome",
        "/usr/bin/google-chrome-stable",
        "/usr/bin/chromium",
        "/usr/bin/chromium-browser",
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
    ]
    .iter()
    .map(PathBuf::from)
    .collect();
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        let base = PathBuf::from(local_app_data);
        candidates.push(base.join(r"Google\Chrome\Application\chrome.exe"));
        candidates.push(base.join(r"Chromium\Application\chrome.exe"));
        candidates.push(base.join(r"Microsoft\Edge\Application\msedge.exe"));
    }
    if let Some(found) = candidates.into_iter().find(|p| p.is_file()) {
        return Some(found);
    }
    if let Some(path_env) = std::env::var_os("PATH") {
        let names: &[&str] = if cfg!(windows) {
            &["chrome.exe", "chromium.exe", "msedge.exe"]
        } else {
            &[
                "google-chrome",
                "google-chrome-stable",
                "chromium",
                "chromium-browser",
                "microsoft-edge",
            ]
        };
        for dir in std::env::split_paths(&path_env) {
            for name in names {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    // Check Playwright's installed Chromium / headless shell caches across Linux, macOS, Windows.
    let mut cache_roots: Vec<PathBuf> = Vec::new();
    if let Ok(custom) = std::env::var("PLAYWRIGHT_BROWSERS_PATH") {
        let trimmed = custom.trim();
        if !trimmed.is_empty() && trimmed != "0" {
            cache_roots.push(PathBuf::from(trimmed));
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let h = PathBuf::from(&home);
        cache_roots.push(h.join(".cache/ms-playwright"));
        cache_roots.push(h.join("Library/Caches/ms-playwright"));
    }
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        cache_roots.push(PathBuf::from(local_app_data).join("ms-playwright"));
    }
    for root in cache_roots {
        if let Ok(entries) = std::fs::read_dir(&root) {
            let mut dirs: Vec<PathBuf> = entries
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.starts_with("chromium"))
                })
                .collect();
            // Prefer full `chromium-*` builds over `chromium_headless_shell-*`, newest revision first.
            dirs.sort_by(|a, b| {
                let key = |p: &PathBuf| {
                    let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                    let is_headless_shell = name.starts_with("chromium_headless_shell");
                    let rev = name
                        .rsplit_once('-')
                        .and_then(|(_, r)| r.parse::<u64>().ok())
                        .unwrap_or(0);
                    (is_headless_shell, std::cmp::Reverse(rev), std::cmp::Reverse(name.to_owned()))
                };
                key(a).cmp(&key(b))
            });
            for dir in dirs {
                for rel in [
                    "chrome-linux/chrome",
                    "chrome-linux64/chrome",
                    "chrome-mac/Chromium.app/Contents/MacOS/Chromium",
                    "chrome-mac-arm64/Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing",
                    "chrome-mac-x64/Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing",
                    "chrome-win/chrome.exe",
                    "chrome-win64/chrome.exe",
                    "chrome-headless-shell-linux64/chrome-headless-shell",
                    "chrome-linux/headless_shell",
                    "chrome-headless-shell-mac-arm64/chrome-headless-shell",
                    "chrome-headless-shell-mac-x64/chrome-headless-shell",
                    "chrome-headless-shell-win64/chrome-headless-shell.exe",
                ] {
                    let candidate = dir.join(rel);
                    if candidate.is_file() {
                        return Some(candidate);
                    }
                }
            }
        }
    }
    None
}

fn wait_for_cdp_page_ws(
    port: u16,
    timeout: Duration,
    mut child: Option<&mut Child>,
) -> Result<String> {
    let started = Instant::now();
    loop {
        if let Some(c) = child.as_deref_mut() {
            if let Ok(Some(status)) = c.try_wait() {
                return Err(AutomationError::transport(format!(
                    "Chrome exited early ({status}) before DevTools endpoint became ready"
                )));
            }
        }
        if let Ok(body) = http_get_localhost(port, "/json/list") {
            if let Ok(Value::Array(targets)) = serde_json::from_str::<Value>(&body) {
                for t in targets {
                    if t["type"].as_str() == Some("page") {
                        if let Some(ws) = t["webSocketDebuggerUrl"].as_str() {
                            return Ok(ws.to_owned());
                        }
                    }
                }
            }
        }
        if started.elapsed() >= timeout {
            return Err(AutomationError::timeout(format!(
                "Chrome DevTools endpoint on 127.0.0.1:{port} did not become ready"
            )));
        }
        thread::sleep(Duration::from_millis(50));
    }
}

pub(crate) fn http_get_localhost(port: u16, path: &str) -> Result<String> {
    let mut stream = TcpStream::connect(("127.0.0.1", port))?;
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let req = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    stream.write_all(req.as_bytes())?;
    let _ = stream.flush();

    let mut raw = Vec::new();
    let mut buf = [0u8; 8192];
    let mut expected_total: Option<usize> = None;
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                raw.extend_from_slice(&buf[..n]);
                if expected_total.is_none() {
                    if let Some(hdr_end) = find_header_end(&raw) {
                        let headers = String::from_utf8_lossy(&raw[..hdr_end]);
                        for line in headers.lines() {
                            if let Some((k, v)) = line.split_once(':') {
                                if k.trim().eq_ignore_ascii_case("content-length") {
                                    if let Ok(len) = v.trim().parse::<usize>() {
                                        expected_total = Some(hdr_end + 4 + len);
                                    }
                                }
                            }
                        }
                    }
                }
                if let Some(total) = expected_total {
                    if raw.len() >= total {
                        break;
                    }
                }
            }
            Err(e)
                if (e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut)
                    && !raw.is_empty() =>
            {
                break;
            }
            Err(e) => return Err(e.into()),
        }
    }
    let text = String::from_utf8_lossy(&raw);
    let body = text
        .split_once("\r\n\r\n")
        .map(|(_, b)| b.to_owned())
        .unwrap_or_default();
    Ok(body)
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

fn start_static_server(root: PathBuf, isolated: bool) -> Result<(SocketAddr, Arc<AtomicBool>)> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    listener.set_nonblocking(true)?;
    let addr = listener.local_addr()?;
    let stop = Arc::new(AtomicBool::new(false));
    let stop_bg = stop.clone();

    thread::Builder::new()
        .name("FerroUI Static Site".to_owned())
        .spawn(move || {
            while !stop_bg.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let root_c = root.clone();
                        let _ = thread::spawn(move || serve_static_conn(&mut stream, &root_c, isolated));
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        })?;
    Ok((addr, stop))
}

fn serve_static_conn(stream: &mut TcpStream, root: &Path, isolated: bool) {
    // Restore blocking mode on BSD/macOS so large .wasm responses never hit EAGAIN/WouldBlock.
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
    let mut buf = [0u8; 4096];
    let Ok(n) = stream.read(&mut buf) else {
        return;
    };
    let req = String::from_utf8_lossy(&buf[..n]);
    let target = req
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .unwrap_or("/");
    let clean_path = target.split('?').next().unwrap_or("/").trim_start_matches('/');
    let rel = if clean_path.is_empty() {
        "index.html"
    } else {
        clean_path
    };
    if !is_confined_static_rel_path(rel) {
        let _ = stream.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    }
    let full = root.join(rel);
    if let (Ok(canon_root), Ok(canon_full)) = (std::fs::canonicalize(root), std::fs::canonicalize(&full)) {
        if !canon_full.starts_with(&canon_root) {
            let _ = stream.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            return;
        }
    }
    match std::fs::read(&full) {
        Ok(bytes) => {
            let mime = mime_type(&full);
            let extra = if isolated {
                "Cross-Origin-Opener-Policy: same-origin\r\nCross-Origin-Embedder-Policy: require-corp\r\n"
            } else {
                ""
            };
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nCache-Control: no-cache\r\n{extra}Connection: close\r\n\r\n",
                bytes.len()
            );
            let _ = stream.write_all(header.as_bytes());
            let _ = stream.write_all(&bytes);
        }
        Err(_) => {
            let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        }
    }
}

/// Rejects path traversal (`..`, percent-encoded `%2e%2e`, backslashes, or NUL bytes) in static site requests.
pub(crate) fn is_confined_static_rel_path(rel: &str) -> bool {
    if rel.is_empty() || rel.contains('\\') || rel.contains('\0') {
        return false;
    }
    let low = rel.to_ascii_lowercase();
    if low.contains("..") || low.contains("%2e") || low.contains("%5c") {
        return false;
    }
    !rel.starts_with('/')
}

fn mime_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "wasm" => "application/wasm",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "ttf" => "font/ttf",
        "woff2" => "font/woff2",
        "br" => "application/octet-stream",
        _ => "application/octet-stream",
    }
}

// =================================================================================================
// AndroidAdbDriver (ADB port-forward + TCP AutomationServer + Real OS ADB Input & Capture)
// =================================================================================================

/// Driver for Android devices & emulators combining loopback `AutomationServer` (forwarded over
/// `adb forward`) with native OS-level `adb` input, `screencap`, and `screenrecord`.
pub struct AndroidAdbDriver {
    adb_bin: PathBuf,
    serial: String,
    local_port: u16,
    tcp: TcpDriver,
}

impl AndroidAdbDriver {
    /// Connects to a running Android app listening on `device_port` via `adb forward`.
    pub fn connect(
        adb_bin: impl Into<PathBuf>,
        serial: impl Into<String>,
        device_port: u16,
        token: Option<String>,
        timeout: Duration,
    ) -> Result<Self> {
        let adb_bin = adb_bin.into();
        let serial = serial.into();
        let local_port = pick_free_port()?;
        let fwd_status = ProcessCommand::new(&adb_bin)
            .args([
                "-s",
                &serial,
                "forward",
                &format!("tcp:{local_port}"),
                &format!("tcp:{device_port}"),
            ])
            .status()
            .map_err(|e| AutomationError::transport(format!("adb forward failed: {e}")))?;
        if !fwd_status.success() {
            return Err(AutomationError::transport("adb forward returned non-zero status"));
        }

        struct AdbForwardGuard {
            adb_bin: PathBuf,
            serial: String,
            local_port: u16,
            active: bool,
        }
        impl Drop for AdbForwardGuard {
            fn drop(&mut self) {
                if self.active {
                    let _ = ProcessCommand::new(&self.adb_bin)
                        .args([
                            "-s",
                            &self.serial,
                            "forward",
                            "--remove",
                            &format!("tcp:{}", self.local_port),
                        ])
                        .status();
                }
            }
        }
        let mut forward_guard = AdbForwardGuard {
            adb_bin: adb_bin.clone(),
            serial: serial.clone(),
            local_port,
            active: true,
        };

        let started = Instant::now();
        let tcp = loop {
            if let Ok(mut drv) = TcpDriver::connect(format!("127.0.0.1:{local_port}"), token.clone()) {
                if drv.send(Command::Ping).is_ok() {
                    break drv;
                }
            }
            if started.elapsed() >= timeout {
                return Err(AutomationError::timeout(format!(
                    "timed out connecting to Android automation server on {serial}:{device_port}"
                )));
            }
            thread::sleep(Duration::from_millis(250));
        };
        forward_guard.active = false;
        Ok(Self {
            adb_bin,
            serial,
            local_port,
            tcp,
        })
    }

    /// Returns the forwarded loopback host address (`127.0.0.1:<local_port>`) wired by `adb forward`.
    pub fn local_addr(&self) -> String {
        format!("127.0.0.1:{}", self.local_port)
    }

    /// Sends an OS-level Android tap via `adb shell input tap`.
    pub fn os_tap(&self, x: i32, y: i32) -> Result<()> {
        self.adb_shell(&["input", "tap", &x.to_string(), &y.to_string()])
    }

    /// Sends an OS-level Android swipe via `adb shell input swipe`.
    pub fn os_swipe(&self, x1: i32, y1: i32, x2: i32, y2: i32, duration_ms: u32) -> Result<()> {
        self.adb_shell(&[
            "input",
            "swipe",
            &x1.to_string(),
            &y1.to_string(),
            &x2.to_string(),
            &y2.to_string(),
            &duration_ms.to_string(),
        ])
    }

    /// Sends an OS-level Android key event via `adb shell input keyevent`.
    pub fn os_keyevent(&self, keycode: &str) -> Result<()> {
        self.adb_shell(&["input", "keyevent", keycode])
    }

    /// Captures the raw PNG bytes of the Android device framebuffer via `adb exec-out screencap -p`.
    pub fn os_screencap_png(&self) -> Result<Vec<u8>> {
        let output = ProcessCommand::new(&self.adb_bin)
            .args(["-s", &self.serial, "exec-out", "screencap", "-p"])
            .output()
            .map_err(|e| AutomationError::transport(format!("adb screencap failed: {e}")))?;
        if !output.status.success() || output.stdout.is_empty() {
            return Err(AutomationError::transport("adb screencap returned empty output"));
        }
        Ok(output.stdout)
    }

    /// Captures the real Android device framebuffer via `adb exec-out screencap -p`.
    pub fn os_screencap(&self) -> Result<ImageBuffer> {
        let bytes = self.os_screencap_png()?;
        ImageBuffer::from_png(&bytes)
    }

    fn adb_shell(&self, args: &[&str]) -> Result<()> {
        let status = ProcessCommand::new(&self.adb_bin)
            .args(["-s", &self.serial, "shell"])
            .args(args)
            .status()
            .map_err(|e| AutomationError::transport(format!("adb shell failed: {e}")))?;
        if !status.success() {
            return Err(AutomationError::transport(format!(
                "adb shell {:?} exited with {status}",
                args
            )));
        }
        Ok(())
    }
}

impl Drop for AndroidAdbDriver {
    fn drop(&mut self) {
        let _ = ProcessCommand::new(&self.adb_bin)
            .args([
                "-s",
                &self.serial,
                "forward",
                "--remove",
                &format!("tcp:{}", self.local_port),
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

impl AutomationDriver for AndroidAdbDriver {
    fn driver_name(&self) -> &str {
        "android-adb"
    }

    fn send(&mut self, command: Command) -> Result<Value> {
        self.tcp.send(command)
    }

    fn capture_screenshot_png(
        &mut self,
        window_id: Option<crate::protocol::NodeId>,
        scale: f64,
    ) -> Result<Vec<u8>> {
        self.os_screencap_png()
            .or_else(|_| self.tcp.capture_screenshot_png(window_id, scale))
    }

    fn capture_screenshot(&mut self, scale: f64) -> Result<ImageBuffer> {
        self.os_screencap().or_else(|_| self.tcp.capture_screenshot(scale))
    }
}

// =================================================================================================
// IosSimDriver (iOS Simulator loopback TCP + xcrun simctl OS Capture & Video)
// =================================================================================================

/// Driver for iOS Simulator apps combining shared-loopback `AutomationServer` TCP with native
/// `xcrun simctl` OS screenshots, video recording, and appearance control.
pub struct IosSimDriver {
    udid: String,
    bundle_id: String,
    tcp: TcpDriver,
    video_proc: Option<Child>,
}

impl IosSimDriver {
    /// Connects to a FerroUI iOS Simulator app launched with `SIMCTL_CHILD_FERROUI_AUTOMATION_PORT`.
    pub fn connect(
        udid: impl Into<String>,
        bundle_id: impl Into<String>,
        port: u16,
        token: Option<String>,
        timeout: Duration,
    ) -> Result<Self> {
        let udid = udid.into();
        let bundle_id = bundle_id.into();
        let started = Instant::now();
        let tcp = loop {
            if let Ok(mut drv) = TcpDriver::connect(format!("127.0.0.1:{port}"), token.clone()) {
                if drv.send(Command::Ping).is_ok() {
                    break drv;
                }
            }
            if started.elapsed() >= timeout {
                return Err(AutomationError::timeout(format!(
                    "timed out connecting to iOS Simulator automation server at 127.0.0.1:{port}"
                )));
            }
            thread::sleep(Duration::from_millis(200));
        };
        Ok(Self {
            udid,
            bundle_id,
            tcp,
            video_proc: None,
        })
    }

    /// Captures a native iOS Simulator screenshot via `xcrun simctl io <udid> screenshot`.
    pub fn os_screenshot_png(&self) -> Result<Vec<u8>> {
        static SHOT_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let seq = SHOT_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp = std::env::temp_dir().join(format!(
            "ferroui-ios-shot-{}-{seq}.png",
            std::process::id(),
        ));
        let status = ProcessCommand::new("xcrun")
            .args(["simctl", "io", &self.udid, "screenshot"])
            .arg(&tmp)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| AutomationError::transport(format!("xcrun simctl screenshot failed: {e}")))?;
        if !status.success() {
            let _ = std::fs::remove_file(&tmp);
            return Err(AutomationError::transport("xcrun simctl screenshot returned non-zero"));
        }
        let bytes = std::fs::read(&tmp)?;
        let _ = std::fs::remove_file(&tmp);
        Ok(bytes)
    }

    /// Captures a native iOS Simulator screenshot via `xcrun simctl io <udid> screenshot`.
    pub fn os_screenshot(&self) -> Result<ImageBuffer> {
        let bytes = self.os_screenshot_png()?;
        ImageBuffer::from_png(&bytes)
    }

    /// Starts native H.264 `.mp4` recording via `xcrun simctl io <udid> recordVideo`.
    pub fn start_os_video(&mut self, output: impl AsRef<Path>) -> Result<()> {
        if let Some(parent) = output.as_ref().parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let child = ProcessCommand::new("xcrun")
            .args(["simctl", "io", &self.udid, "recordVideo", "--force"])
            .arg(output.as_ref())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| AutomationError::transport(format!("simctl recordVideo failed: {e}")))?;
        self.video_proc = Some(child);
        Ok(())
    }

    /// Stops native `simctl recordVideo` gracefully with SIGINT so the MP4 moov atom is flushed.
    pub fn stop_os_video(&mut self) {
        if let Some(mut child) = self.video_proc.take() {
            #[cfg(unix)]
            unsafe {
                libc::kill(child.id() as libc::pid_t, libc::SIGINT);
            }
            let _ = child.wait();
        }
    }

    /// Switches iOS Simulator appearance (`"light"` or `"dark"`).
    pub fn set_appearance(&self, mode: &str) -> Result<()> {
        let status = ProcessCommand::new("xcrun")
            .args(["simctl", "ui", &self.udid, "appearance", mode])
            .status()
            .map_err(|e| AutomationError::transport(format!("simctl ui appearance failed: {e}")))?;
        if !status.success() {
            return Err(AutomationError::transport("simctl ui appearance failed"));
        }
        Ok(())
    }

    pub fn bundle_id(&self) -> &str {
        &self.bundle_id
    }
}

impl Drop for IosSimDriver {
    fn drop(&mut self) {
        self.stop_os_video();
    }
}

impl AutomationDriver for IosSimDriver {
    fn driver_name(&self) -> &str {
        "ios-sim"
    }

    fn send(&mut self, command: Command) -> Result<Value> {
        self.tcp.send(command)
    }

    fn capture_screenshot_png(
        &mut self,
        window_id: Option<crate::protocol::NodeId>,
        scale: f64,
    ) -> Result<Vec<u8>> {
        self.os_screenshot_png()
            .or_else(|_| self.tcp.capture_screenshot_png(window_id, scale))
    }

    fn capture_screenshot(&mut self, scale: f64) -> Result<ImageBuffer> {
        self.os_screenshot().or_else(|_| self.tcp.capture_screenshot(scale))
    }
}

/// Creates a private, cryptographically random temporary directory (`0700` on Unix) using
/// atomic `create_dir` so pre-existing symlinks in `/tmp` or `%TEMP%` cannot be followed.
pub(crate) fn create_secure_temp_dir(prefix: &str) -> Result<PathBuf> {
    let base = std::env::temp_dir();
    for _ in 0..32 {
        let mut bytes = [0u8; 16];
        getrandom::fill(&mut bytes).map_err(|e| {
            AutomationError::transport(format!("failed to obtain OS randomness for temp dir: {e}"))
        })?;
        let mut hex = String::with_capacity(32);
        for b in bytes {
            use std::fmt::Write as _;
            let _ = write!(&mut hex, "{b:02x}");
        }
        let path = base.join(format!("{prefix}-{hex}"));
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        match builder.create(&path) {
            Ok(()) => return Ok(path),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err(AutomationError::transport(format!(
                    "failed to create secure temp directory {}: {e}",
                    path.display()
                )));
            }
        }
    }
    Err(AutomationError::transport(
        "failed to create unique secure temp directory after retries",
    ))
}
