//! Embedded zero-dependency loopback HTTP/1.1 + SSE local browser setup wizard (`ferroui setup --browser`).
//!
//! Security invariants:
//! - Binds strictly to `127.0.0.1:0` (ephemeral loopback port, never `0.0.0.0`).
//! - Generates a 256-bit cryptographic session nonce (`getrandom::fill`) embedded in the launch URL.
//! - Validates `Host` (`127.0.0.1:<port>` or `localhost:<port>`) on every request.
//! - Validates `Origin` strictly on every `POST` mutation (must match loopback origin or be absent for same-origin fetch).
//! - Validates `X-FerroUI-Token` (or `?token=` for initial document/SSE load) in constant time.
//! - Streams live `RemediationEvent` updates via Server-Sent Events (`text/event-stream`).

use ferroui_setup_core::config::config_file_path;
use ferroui_setup_core::crypto::{constant_time_eq, hex_encode};
use ferroui_setup_core::env::SystemProbeEnv;
use ferroui_setup_core::probes::TargetFilter;
use ferroui_setup_core::remediation::{execute_plans, ExecutionOptions};
use ferroui_setup_core::wizard::WizardState;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

/// Running loopback browser wizard server handle (usable directly in integration tests).
pub struct BrowserWizardServer {
    pub addr: SocketAddr,
    pub token: String,
    pub shutdown: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl BrowserWizardServer {
    pub fn launch_url(&self) -> String {
        format!("http://127.0.0.1:{}/?token={}", self.addr.port(), self.token)
    }

    pub fn stop(mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(self.addr);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }

    pub fn wait(mut self) {
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

struct SharedWizard {
    state: Mutex<WizardState>,
    events: Mutex<Vec<String>>,
    dry_run: bool,
    config_path: std::path::PathBuf,
}

/// Start the authenticated loopback browser setup wizard on `127.0.0.1:0`.
pub fn start_browser_wizard_server(
    initial_state: WizardState,
    dry_run: bool,
    config_path: std::path::PathBuf,
) -> Result<BrowserWizardServer, String> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("failed to bind 127.0.0.1 ephemeral port: {e}"))?;
    let addr = listener
        .local_addr()
        .map_err(|e| format!("failed to query loopback address: {e}"))?;
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("failed to set nonblocking: {e}"))?;

    let mut raw_token = [0u8; 32];
    getrandom::fill(&mut raw_token).map_err(|e| format!("CSPRNG failure: {e}"))?;
    let token = hex_encode(&raw_token);

    let shutdown = Arc::new(AtomicBool::new(false));
    let shared = Arc::new(SharedWizard {
        state: Mutex::new(initial_state),
        events: Mutex::new(Vec::new()),
        dry_run,
        config_path,
    });

    let srv_shutdown = Arc::clone(&shutdown);
    let srv_token = token.clone();
    let port = addr.port();

    let handle = thread::spawn(move || {
        while !srv_shutdown.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, _peer)) => {
                    let _ = stream.set_nonblocking(false);
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
                    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
                    let st = Arc::clone(&shared);
                    let sd = Arc::clone(&srv_shutdown);
                    let tok = srv_token.clone();
                    thread::spawn(move || {
                        handle_connection(stream, port, &tok, st, sd);
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(25));
                }
                Err(_) => break,
            }
        }
    });

    Ok(BrowserWizardServer {
        addr,
        token,
        shutdown,
        handle: Some(handle),
    })
}

/// Launch the loopback browser wizard, open the user's browser, and block until finished.
pub fn run_browser_wizard(initial_state: WizardState, dry_run: bool) -> Result<u8, String> {
    let server = start_browser_wizard_server(initial_state, dry_run, config_file_path())?;
    let url = server.launch_url();
    println!("FerroUI Setup Wizard running at {url}");
    println!("Bound strictly to 127.0.0.1 with a one-time session token. Close or finish in the browser to exit.");
    if std::env::var("FERROUI_NO_OPEN_BROWSER").ok().as_deref() != Some("1") {
        let _ = open_in_default_browser(&url);
    }
    server.wait();
    Ok(0)
}

fn open_in_default_browser(url: &str) -> Result<(), String> {
    let status = if cfg!(target_os = "macos") {
        Command::new("open").arg(url).status()
    } else if cfg!(windows) {
        Command::new("cmd").args(["/C", "start", "", url]).status()
    } else {
        Command::new("xdg-open").arg(url).status()
    };
    status
        .map_err(|e| format!("failed to open browser: {e}"))
        .map(|_| ())
}

struct ParsedHttpRequest {
    method: String,
    path: String,
    query: BTreeMap<String, String>,
    headers: BTreeMap<String, String>,
    body: Vec<u8>,
}

fn read_http_request(stream: &mut TcpStream) -> Option<ParsedHttpRequest> {
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).ok()? == 0 {
        return None;
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?.to_string();
    let raw_target = parts.next()?.to_string();

    let (path, query_str) = match raw_target.split_once('?') {
        Some((p, q)) => (p.to_string(), q),
        None => (raw_target, ""),
    };
    let mut query = BTreeMap::new();
    for pair in query_str.split('&').filter(|s| !s.is_empty()) {
        if let Some((k, v)) = pair.split_once('=') {
            query.insert(k.to_string(), v.to_string());
        }
    }

    let mut headers = BTreeMap::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).ok()? == 0 {
            break;
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }

    let content_len = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0)
        .min(1_048_576);
    let mut body = vec![0u8; content_len];
    if content_len > 0 {
        reader.read_exact(&mut body).ok()?;
    }

    Some(ParsedHttpRequest { method, path, query, headers, body })
}

fn is_valid_loopback_host(host: &str, port: u16) -> bool {
    let h = host.trim().to_ascii_lowercase();
    h == format!("127.0.0.1:{port}") || h == format!("localhost:{port}")
}

fn is_valid_loopback_origin(origin: &str, port: u16) -> bool {
    let o = origin.trim().to_ascii_lowercase();
    o == format!("http://127.0.0.1:{port}") || o == format!("http://localhost:{port}")
}

fn write_response(stream: &mut TcpStream, status: u16, reason: &str, content_type: &str, body: &[u8]) {
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Cache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\n\
         Connection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn handle_connection(
    mut stream: TcpStream,
    port: u16,
    expected_token: &str,
    shared: Arc<SharedWizard>,
    shutdown: Arc<AtomicBool>,
) {
    let Some(req) = read_http_request(&mut stream) else {
        return;
    };

    // 1. Strict Host header validation prevents DNS rebinding attacks.
    let host_ok = req
        .headers
        .get("host")
        .map(|h| is_valid_loopback_host(h, port))
        .unwrap_or(false);
    if !host_ok {
        write_response(&mut stream, 403, "Forbidden", "text/plain", b"Forbidden: invalid Host header");
        return;
    }

    // 2. Strict Origin validation on every POST mutation prevents CSRF.
    if req.method == "POST" {
        if let Some(origin) = req.headers.get("origin") {
            if !is_valid_loopback_origin(origin, port) {
                write_response(
                    &mut stream,
                    403,
                    "Forbidden",
                    "text/plain",
                    b"Forbidden: cross-origin request rejected",
                );
                return;
            }
        }
    }

    // 3. Constant-time session bearer token validation.
    let supplied_token = req
        .headers
        .get("x-ferroui-token")
        .cloned()
        .or_else(|| req.query.get("token").cloned())
        .unwrap_or_default();
    if !constant_time_eq(supplied_token.as_bytes(), expected_token.as_bytes()) {
        write_response(
            &mut stream,
            401,
            "Unauthorized",
            "text/plain",
            b"Unauthorized: invalid or missing session token",
        );
        return;
    }

    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/") => {
            let html = WIZARD_SPA_HTML.replace("__FERROUI_TOKEN__", expected_token);
            write_response(&mut stream, 200, "OK", "text/html; charset=utf-8", html.as_bytes());
        }
        ("GET", "/api/state") => {
            let st = shared.state.lock().unwrap();
            let body = serde_json::to_vec(&*st).unwrap_or_else(|_| b"{}".to_vec());
            write_response(&mut stream, 200, "OK", "application/json", &body);
        }
        ("POST", "/api/targets") => {
            let Ok(payload) = serde_json::from_slice::<Value>(&req.body) else {
                write_response(&mut stream, 400, "Bad Request", "application/json", b"{\"error\":\"invalid JSON\"}");
                return;
            };
            let mut st = shared.state.lock().unwrap();
            if let Some(arr) = payload.get("targets").and_then(Value::as_array) {
                let mut parsed = Vec::new();
                for v in arr.iter().filter_map(Value::as_str) {
                    if let Ok(t) = TargetFilter::parse(v) {
                        parsed.push(t);
                    }
                }
                if !parsed.is_empty() {
                    st.selected_targets = parsed;
                }
            }
            if let Some(v) = payload.get("include_interop").and_then(Value::as_bool) {
                st.include_interop = v;
            }
            if let Some(v) = payload.get("include_cross").and_then(Value::as_bool) {
                st.include_cross = v;
            }
            if let Some(v) = payload.get("include_signing").and_then(Value::as_bool) {
                st.include_signing = v;
            }
            let body = serde_json::to_vec(&*st).unwrap_or_else(|_| b"{}".to_vec());
            write_response(&mut stream, 200, "OK", "application/json", &body);
        }
        ("POST", "/api/scan") => {
            let env = SystemProbeEnv::from_current_dir();
            let mut st = shared.state.lock().unwrap();
            st.run_scan(&env);
            let body = serde_json::to_vec(&*st).unwrap_or_else(|_| b"{}".to_vec());
            write_response(&mut stream, 200, "OK", "application/json", &body);
        }
        ("POST", "/api/install") => {
            let (plans, cfg) = {
                let st = shared.state.lock().unwrap();
                (st.pending_plans.clone(), st.config.clone())
            };
            let sh = Arc::clone(&shared);
            thread::spawn(move || {
                let env = SystemProbeEnv::from_current_dir();
                let summary = execute_plans(
                    &plans,
                    &env,
                    &cfg,
                    &ExecutionOptions {
                        dry_run: sh.dry_run,
                        include_warnings: false,
                        verify_after_step: !sh.dry_run,
                    },
                    |ev| {
                        if let Ok(line) = serde_json::to_string(&ev) {
                            sh.events.lock().unwrap().push(line);
                        }
                    },
                );
                if let Ok(done) = serde_json::to_string(&json!({"event":"complete","summary":summary})) {
                    sh.events.lock().unwrap().push(done);
                }
            });
            write_response(&mut stream, 202, "Accepted", "application/json", b"{\"started\":true}");
        }
        ("GET", "/api/events") => {
            let header = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n";
            if stream.write_all(header.as_bytes()).is_err() {
                return;
            }
            let evs = shared.events.lock().unwrap().clone();
            for ev in evs {
                let _ = stream.write_all(format!("data: {ev}\n\n").as_bytes());
            }
            let _ = stream.flush();
        }
        ("POST", "/api/defaults") => {
            let Ok(payload) = serde_json::from_slice::<Value>(&req.body) else {
                write_response(&mut stream, 400, "Bad Request", "application/json", b"{\"error\":\"invalid JSON\"}");
                return;
            };
            let mut st = shared.state.lock().unwrap();
            if let Some(obj) = payload.as_object() {
                for (k, v) in obj {
                    if let Some(s) = v.as_str() {
                        if let Err(err) = st.config.set_key(k, s) {
                            let body = serde_json::to_vec(&json!({"error": err})).unwrap();
                            write_response(&mut stream, 400, "Bad Request", "application/json", &body);
                            return;
                        }
                    }
                }
            }
            if !shared.dry_run {
                if let Err(err) = st.save_config(&shared.config_path) {
                    let body = serde_json::to_vec(&json!({"error": err})).unwrap();
                    write_response(&mut stream, 500, "Internal Server Error", "application/json", &body);
                    return;
                }
            }
            let body = serde_json::to_vec(&json!({
                "saved": !shared.dry_run,
                "recommended_init": st.recommended_init_command()
            }))
            .unwrap();
            write_response(&mut stream, 200, "OK", "application/json", &body);
        }
        ("POST", "/api/finish") => {
            write_response(&mut stream, 200, "OK", "application/json", b"{\"closing\":true}");
            shutdown.store(true, Ordering::SeqCst);
        }
        _ => {
            write_response(&mut stream, 404, "Not Found", "text/plain", b"Not Found");
        }
    }
}

/// Embedded single-page local setup wizard (< 8 KB, zero external assets, auto light/dark).
const WIZARD_SPA_HTML: &str = r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>FerroUI Setup Wizard</title>
<style>
:root { color-scheme: light dark; --bg:#f7f8fa; --card:#fff; --fg:#14181f; --muted:#5c6675; --acc:#2563eb; --ok:#15803d; --warn:#b45309; --fail:#b91c1c; --bd:#dce1e8; }
@media (prefers-color-scheme: dark) {
  :root { --bg:#0f131a; --card:#171d26; --fg:#eef2f7; --muted:#9aa5b5; --acc:#60a5fa; --ok:#4ade80; --warn:#fbbf24; --fail:#f87171; --bd:#293241; }
}
body { margin:0; font-family:system-ui,-apple-system,sans-serif; background:var(--bg); color:var(--fg); }
main { max-width:860px; margin:2rem auto; padding:0 1rem; }
.card { background:var(--card); border:1px solid var(--bd); border-radius:12px; padding:1.5rem; margin-bottom:1rem; }
.steps { display:flex; gap:.5rem; flex-wrap:wrap; margin-bottom:1rem; }
.step { padding:.35rem .7rem; border-radius:999px; border:1px solid var(--bd); font-size:.85rem; color:var(--muted); }
.step.active { border-color:var(--acc); color:var(--acc); font-weight:600; }
button { background:var(--acc); color:#fff; border:none; border-radius:8px; padding:.6rem 1rem; font-weight:600; cursor:pointer; }
button.secondary { background:transparent; color:var(--fg); border:1px solid var(--bd); }
label { display:block; margin:.5rem 0 .2rem; font-size:.9rem; color:var(--muted); }
input, select { width:100%; box-sizing:border-box; padding:.5rem .65rem; border-radius:8px; border:1px solid var(--bd); background:var(--bg); color:var(--fg); }
.row { display:flex; gap:.75rem; flex-wrap:wrap; align-items:center; margin-top:1rem; }
.badge { display:inline-block; padding:.15rem .45rem; border-radius:6px; font-size:.75rem; font-weight:700; margin-right:.5rem; }
.pass { color:var(--ok); } .warn { color:var(--warn); } .fail { color:var(--fail); }
pre { background:var(--bg); border:1px solid var(--bd); padding:.75rem; border-radius:8px; overflow:auto; max-height:240px; }
</style>
</head>
<body>
<main>
  <h1>FerroUI Guided Setup</h1>
  <div class="steps" id="steps"></div>
  <div class="card" id="panel">Loading...</div>
</main>
<script>
const TOKEN = "__FERROUI_TOKEN__";
const STEPS = ["1. Targets","2. Scan","3. Install","4. Defaults","5. Advanced","6. Summary"];
let step = 0, state = null, recommendedInit = "ferroui init my-app";

async function api(path, method="GET", body=null) {
  const opts = { method, headers: { "X-FerroUI-Token": TOKEN } };
  if (body !== null) { opts.headers["Content-Type"] = "application/json"; opts.body = JSON.stringify(body); }
  const res = await fetch(path, opts);
  return res.json();
}

function renderSteps() {
  document.getElementById("steps").innerHTML = STEPS.map((s,i)=>
    `<span class="step ${i===step?'active':''}">${s}</span>`).join("");
}

function render() {
  renderSteps();
  const el = document.getElementById("panel");
  if (!state) return;
  if (step === 0) {
    const cur = new Set(state.selected_targets || ["desktop"]);
    const choices = ["desktop","browser","android","ios","headless"];
    el.innerHTML = `<h2>Select Target Platforms</h2>
      <p>Choose the platforms you plan to build for with FerroUI.</p>
      ${choices.map(c=>`<label><input type="checkbox" value="${c}" ${cur.has(c)?"checked":""} class="tgt" style="width:auto"> ${c}</label>`).join("")}
      <div class="row"><button onclick="nextTargets()">Scan Environment</button></div>`;
  } else if (step === 1) {
    const probes = (state.last_report && state.last_report.probes) || [];
    el.innerHTML = `<h2>Environment Scan</h2>
      <div>${probes.map(p=>`<div><span class="badge ${p.status}">${p.status.toUpperCase()}</span><strong>${p.id}</strong> — ${p.details}</div>`).join("")}</div>
      <div class="row"><button class="secondary" onclick="step=0;render()">Back</button><button onclick="step=2;render()">Continue to Install</button></div>`;
  } else if (step === 2) {
    const plans = state.pending_plans || [];
    el.innerHTML = `<h2>Dependency Installation</h2>
      ${plans.length===0 ? "<p>All required checks passed!</p>" :
        plans.map(p=>`<div><strong>${p.probe_id}</strong>: ${p.summary}</div>`).join("") +
        `<div class="row"><button onclick="runInstall()">Install Automated Steps</button><button class="secondary" onclick="rescan()">Re-check</button></div><pre id="log"></pre>`}
      <div class="row"><button class="secondary" onclick="step=1;render()">Back</button><button onclick="step=3;render()">Global Defaults</button></div>`;
  } else if (step === 3) {
    const c = state.config;
    el.innerHTML = `<h2>Global Defaults</h2>
      <label>Author Name<input id="an" value="${c.author.name||""}"></label>
      <label>Author Email<input id="ae" value="${c.author.email||""}"></label>
      <label>Bundle ID Prefix<input id="bp" value="${c.defaults.bundle_id_prefix||"com.example"}"></label>
      <label>Default Template<select id="dt">${["rsx","builders","xaml-mvvm","xaml-codebehind","cross-platform","control-lib"].map(t=>`<option ${c.defaults.template===t?"selected":""}>${t}</option>`).join("")}</select></label>
      <label>Default Theme<select id="th">${["fluent","winui3","material3","macos26","simple"].map(t=>`<option ${c.defaults.theme===t?"selected":""}>${t}</option>`).join("")}</select></label>
      <label>Default Renderer<select id="rn">${["skia","vello","vello-hybrid","vello-gpu","progpu","progpu-rust"].map(r=>`<option ${c.defaults.renderer===r?"selected":""}>${r}</option>`).join("")}</select></label>
      <div class="row"><button class="secondary" onclick="step=2;render()">Back</button><button onclick="step=4;render()">Advanced (Optional)</button></div>`;
  } else if (step === 4) {
    const c = state.config;
    el.innerHTML = `<h2>Cross-Compilation & Code Signing (Optional)</h2>
      <p>Only non-secret profile names and environment variable names are stored in config.toml.</p>
      <label>Preferred Cross Backend<select id="cb">${["zig","docker","cross"].map(x=>`<option ${c.cross.preferred_backend===x?"selected":""}>${x}</option>`).join("")}</select></label>
      <label>macOS Notary Profile Name<input id="np" value="${c.signing.macos_notary_profile||""}"></label>
      <div class="row"><button class="secondary" onclick="step=3;render()">Back</button><button onclick="saveDefaults()">Save & Finish</button></div>`;
  } else {
    el.innerHTML = `<h2>Ready to Build with FerroUI</h2>
      <p>Your global configuration has been saved.</p>
      <pre>${recommendedInit}</pre>
      <div class="row"><button onclick="finishWizard()">Close Setup Server</button></div>`;
  }
}

async function nextTargets() {
  const targets = [...document.querySelectorAll(".tgt:checked")].map(x=>x.value);
  await api("/api/targets","POST",{ targets: targets.length ? targets : ["desktop"] });
  state = await api("/api/scan","POST",{});
  step = 1; render();
}
async function rescan() { state = await api("/api/scan","POST",{}); render(); }
async function runInstall() {
  await api("/api/install","POST",{});
  const log = document.getElementById("log");
  const poll = setInterval(async ()=>{
    const res = await fetch(`/api/events?token=${TOKEN}`);
    const txt = await res.text();
    if (log) log.textContent = txt;
    if (txt.includes('"event":"complete"')) clearInterval(poll);
  }, 400);
}
async function saveDefaults() {
  const body = {
    "author.name": document.getElementById("an")?.value ?? state.config.author.name,
    "author.email": document.getElementById("ae")?.value ?? state.config.author.email,
    "defaults.bundle_id_prefix": document.getElementById("bp")?.value ?? state.config.defaults.bundle_id_prefix,
    "defaults.template": document.getElementById("dt")?.value ?? state.config.defaults.template,
    "defaults.theme": document.getElementById("th")?.value ?? state.config.defaults.theme,
    "defaults.renderer": document.getElementById("rn")?.value ?? state.config.defaults.renderer,
    "cross.preferred_backend": document.getElementById("cb")?.value ?? state.config.cross.preferred_backend,
    "signing.macos_notary_profile": document.getElementById("np")?.value ?? state.config.signing.macos_notary_profile,
  };
  const out = await api("/api/defaults","POST",body);
  recommendedInit = out.recommended_init || recommendedInit;
  step = 5; render();
}
async function finishWizard() {
  await api("/api/finish","POST",{});
  document.getElementById("panel").innerHTML = "<h2>Setup Complete</h2><p>You may close this browser tab.</p>";
}
api("/api/state").then(s=>{ state = s; render(); });
</script>
</body>
</html>
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_setup_core::config::GlobalConfig;

    fn send_raw_http(addr: SocketAddr, req: &str) -> String {
        let mut s = TcpStream::connect(addr).unwrap();
        s.write_all(req.as_bytes()).unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        out
    }

    #[test]
    fn browser_server_enforces_token_host_and_origin_security() {
        let cfg_path = std::env::temp_dir().join(format!("ferroui-bw-test-{}.toml", std::process::id()));
        let srv = start_browser_wizard_server(WizardState::new(GlobalConfig::default()), true, cfg_path)
            .unwrap();
        let port = srv.addr.port();

        // 1. Missing token -> 401
        let r1 = send_raw_http(
            srv.addr,
            &format!("GET /api/state HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"),
        );
        assert!(r1.starts_with("HTTP/1.1 401"));

        // 2. Evil Host header -> 403
        let r2 = send_raw_http(
            srv.addr,
            &format!(
                "GET /api/state HTTP/1.1\r\nHost: evil.example:{port}\r\nX-FerroUI-Token: {}\r\n\r\n",
                srv.token
            ),
        );
        assert!(r2.starts_with("HTTP/1.1 403"));

        // 3. Cross-origin POST -> 403
        let r3 = send_raw_http(
            srv.addr,
            &format!(
                "POST /api/targets HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: https://evil.example\r\nX-FerroUI-Token: {}\r\nContent-Length: 2\r\n\r\n{{}}",
                srv.token
            ),
        );
        assert!(r3.starts_with("HTTP/1.1 403"));

        // 4. Valid loopback Host + Origin + Token -> 200
        let r4 = send_raw_http(
            srv.addr,
            &format!(
                "GET /api/state HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-FerroUI-Token: {}\r\n\r\n",
                srv.token
            ),
        );
        assert!(r4.starts_with("HTTP/1.1 200"));
        assert!(r4.contains("welcome_targets"));

        srv.stop();
    }
}
