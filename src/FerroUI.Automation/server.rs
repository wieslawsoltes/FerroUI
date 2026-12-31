//! Zero-dependency loopback TCP NDJSON server for driving any native FerroUI application
//! (macOS, Windows, Linux, Android via `adb forward`, and iOS Simulator via shared loopback).

use crate::host::AutomationHost;
use crate::protocol::{WireRequest, WireResponse};
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, Instant};

/// Configuration options for [`AutomationServer`].
#[derive(Clone, Debug)]
pub struct ServerOptions {
    /// Loopback port to bind (`0` chooses an ephemeral port).
    pub port: u16,
    /// Optional fixed bearer token. When `None` and `require_auth` is true, a random 256-bit token is generated.
    pub token: Option<String>,
    /// Whether clients must present a matching bearer token on every wire request.
    pub require_auth: bool,
    /// Maximum time to wait for a single UI-thread dispatch to complete.
    pub dispatch_timeout: Duration,
    /// Allow dispatching raw input and automation patterns.
    pub allow_input: bool,
    /// Allow setting/clearing control properties.
    pub allow_property_writes: bool,
}

impl Default for ServerOptions {
    fn default() -> Self {
        Self {
            port: 0,
            token: None,
            require_auth: true,
            dispatch_timeout: Duration::from_secs(45),
            allow_input: true,
            allow_property_writes: true,
        }
    }
}

/// Handle to a running loopback TCP automation server. Dropping this handle stops accepting new
/// requests and terminates background listener threads.
pub struct AutomationServer {
    addr: SocketAddr,
    token: Option<String>,
    stop: Arc<AtomicBool>,
}

impl AutomationServer {
    /// Starts an automation server bound to `127.0.0.1:<port>` on the current UI thread.
    pub fn start(port: u16) -> io::Result<Self> {
        Self::start_with_options(ServerOptions {
            port,
            ..Default::default()
        })
    }

    /// Starts an automation server with custom options on the current UI thread.
    pub fn start_with_options(options: ServerOptions) -> io::Result<Self> {
        let dispatcher = Dispatcher::ui_thread();
        dispatcher.verify_access();
        let bind_addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), options.port);
        let listener = TcpListener::bind(bind_addr)?;
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?;

        let token = if options.require_auth {
            Some(match options.token {
                Some(t) => t,
                None => generate_token()?,
            })
        } else {
            None
        };

        let stop = Arc::new(AtomicBool::new(false));
        let host = std::rc::Rc::new(
            AutomationHost::new().with_permissions(options.allow_input, options.allow_property_writes),
        );
        // Keep the host alive on the UI thread via a thread-local slot tied to the server stop flag.
        let host_holder = host.clone();
        HOST_REGISTRY.with(|reg| {
            reg.borrow_mut().push((stop.clone(), host_holder));
        });

        let stop_bg = stop.clone();
        let token_bg = token.clone();
        let timeout = options.dispatch_timeout;
        thread::Builder::new()
            .name("FerroUI Automation".to_owned())
            .spawn(move || accept_loop(listener, dispatcher, stop_bg, token_bg, timeout))?;

        Ok(Self { addr, token, stop })
    }

    /// Bound loopback socket address (`127.0.0.1:<port>`).
    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    /// Authentication token required by clients (if `require_auth` was enabled).
    pub fn token(&self) -> Option<&str> {
        self.token.as_deref()
    }

    /// Stops the server explicitly.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Release);
    }
}

impl Drop for AutomationServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = HOST_REGISTRY.try_with(|reg| {
            if let Ok(mut list) = reg.try_borrow_mut() {
                list.retain(|(flag, _)| !flag.load(Ordering::Acquire));
            }
        });
    }
}

ferroui_base::ferro_thread_local! {
    static HOST_REGISTRY: std::cell::RefCell<Vec<(Arc<AtomicBool>, std::rc::Rc<AutomationHost>)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Maximum NDJSON wire request line size accepted by [`AutomationServer`] (64 MiB).
pub const MAX_WIRE_LINE_BYTES: usize = 64 * 1024 * 1024;

/// Constant-time byte-slice equality check preventing bearer-token timing side channels.
pub(crate) fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    let mut diff: u8 = if a.len() == b.len() { 0 } else { 1 };
    let n = a.len().min(b.len());
    for i in 0..n {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

fn generate_token() -> io::Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| io::Error::other(e.to_string()))?;
    let mut hex = String::with_capacity(64);
    for b in bytes {
        hex.push_str(&format!("{b:02x}"));
    }
    Ok(hex)
}

const MAX_WIRE_CLIENTS: usize = 32;

fn accept_loop(
    listener: TcpListener,
    dispatcher: Arc<Dispatcher>,
    stop: Arc<AtomicBool>,
    token: Option<String>,
    timeout: Duration,
) {
    let mut handles: Vec<thread::JoinHandle<()>> = Vec::new();
    while !stop.load(Ordering::Acquire) {
        handles.retain(|h| !h.is_finished());
        match listener.accept() {
            Ok((stream, _peer)) => {
                if handles.len() >= MAX_WIRE_CLIENTS {
                    let _ = stream.shutdown(std::net::Shutdown::Both);
                    continue;
                }
                let disp = dispatcher.clone();
                let stop_c = stop.clone();
                let tok = token.clone();
                if let Ok(h) = thread::Builder::new()
                    .name("FerroUI Auto Client".to_owned())
                    .spawn(move || handle_client(stream, disp, stop_c, tok, timeout))
                {
                    handles.push(h);
                }
            }
            Err(err) if err.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(10));
            }
            Err(_) => {
                thread::sleep(Duration::from_millis(25));
            }
        }
    }
    for h in handles {
        let _ = h.join();
    }
}

fn handle_client(
    stream: TcpStream,
    dispatcher: Arc<Dispatcher>,
    stop: Arc<AtomicBool>,
    expected_token: Option<String>,
    timeout: Duration,
) {
    // On BSD/macOS/iOS, accepted sockets inherit O_NONBLOCK from the non-blocking TcpListener.
    // Explicitly restore blocking mode before setting timeouts so large screenshot writes never
    // fail with EAGAIN/WouldBlock.
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
    let Ok(mut writer) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(stream);
    let mut line = String::new();

    while !stop.load(Ordering::Acquire) {
        let remaining = MAX_WIRE_LINE_BYTES.saturating_sub(line.len());
        match (&mut reader).take((remaining + 1) as u64).read_line(&mut line) {
            Ok(0) => {
                if line.is_empty() {
                    break;
                }
            }
            Ok(_) if line.len() > MAX_WIRE_LINE_BYTES => {
                let response = WireResponse::err(0, "wire request exceeds 64 MiB safety limit");
                if let Ok(encoded) = serde_json::to_string(&response) {
                    let _ = writer.write_all(encoded.as_bytes());
                    let _ = writer.write_all(b"\n");
                    let _ = writer.flush();
                }
                break;
            }
            Ok(_) if !line.ends_with('\n') => {
                // Partial read without trailing newline (EOF or short read); keep accumulating
                // unless EOF was reached above.
                continue;
            }
            Ok(_) => {}
            Err(err)
                if err.kind() == io::ErrorKind::WouldBlock
                    || err.kind() == io::ErrorKind::TimedOut
                    || err.kind() == io::ErrorKind::Interrupted =>
            {
                // Preserve any partial frame already buffered in `line` across read timeouts.
                continue;
            }
            Err(_) => break,
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            line.clear();
            continue;
        }
        let response = match serde_json::from_str::<WireRequest>(trimmed) {
            Err(err) => WireResponse::err(0, format!("malformed request JSON: {err}")),
            Ok(req) => {
                if let Some(expected) = &expected_token {
                    let authorized = req
                        .token
                        .as_deref()
                        .is_some_and(|presented| constant_time_eq(presented.as_bytes(), expected.as_bytes()));
                    if !authorized {
                        WireResponse::err(req.id, "unauthorized: invalid or missing token")
                    } else {
                        dispatch_to_ui(&dispatcher, &stop, timeout, req)
                    }
                } else {
                    dispatch_to_ui(&dispatcher, &stop, timeout, req)
                }
            }
        };
        line.clear();
        if let Ok(encoded) = serde_json::to_string(&response) {
            if writer.write_all(encoded.as_bytes()).is_err()
                || writer.write_all(b"\n").is_err()
                || writer.flush().is_err()
            {
                break;
            }
        }
    }
}

fn dispatch_to_ui(
    dispatcher: &Arc<Dispatcher>,
    stop: &Arc<AtomicBool>,
    timeout: Duration,
    request: WireRequest,
) -> WireResponse {
    let req_id = request.id;
    let (tx, rx) = mpsc::sync_channel(1);
    let stop_flag = stop.clone();
    let pending = Arc::new(AtomicBool::new(true));
    let queued = pending.clone();

    dispatcher.post(
        move || {
            if !queued.swap(false, Ordering::AcqRel) || stop_flag.load(Ordering::Acquire) {
                return;
            }
            let response = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                HOST_REGISTRY.with(|reg| {
                    let guard = reg.borrow();
                    if let Some((_, host)) = guard.iter().rev().find(|(f, _)| !f.load(Ordering::Acquire)) {
                        host.handle_wire(request)
                    } else {
                        WireResponse::err(req_id, "automation host stopped")
                    }
                })
            }))
            .unwrap_or_else(|_| WireResponse::err(req_id, "UI automation command panicked"));
            let _ = tx.send(response);
        },
        DispatcherPriority::NORMAL,
    );

    let started = Instant::now();
    loop {
        if stop.load(Ordering::Acquire) {
            pending.store(false, Ordering::Release);
            return WireResponse::err(req_id, "automation server stopped");
        }
        let remaining = timeout.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            pending.store(false, Ordering::Release);
            return WireResponse::err(req_id, "UI thread dispatch timed out");
        }
        match rx.recv_timeout(remaining.min(Duration::from_millis(25))) {
            Ok(resp) => return resp,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return WireResponse::err(req_id, "UI automation operation cancelled");
            }
        }
    }
}
