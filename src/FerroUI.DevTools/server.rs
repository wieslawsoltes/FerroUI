use crate::Browser;
use ferroui_base::threading::{Dispatcher, DispatcherPriority, DispatcherTimer};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{self, Cursor, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use tungstenite::protocol::WebSocketConfig;
use tungstenite::{Message, WebSocket};

const MAX_CLIENTS: usize = 16;
const MAX_MESSAGE: usize = 16 * 1024 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
enum Operation {
    List,
    Connect(Option<String>),
    Message(u64, String),
    Poll(u64),
    Disconnect(u64),
}
struct Request {
    operation: Operation,
    reply: mpsc::SyncSender<Value>,
    deadline: Instant,
}
/// Hands a request to the UI thread; `false` when it cannot be queued.
type Submit = Arc<dyn Fn(Request) -> bool + Send + Sync>;
#[derive(Clone)]
struct Transport {
    submit: Submit,
    stop: Arc<AtomicBool>,
}
impl Transport {
    fn request(&self, operation: Operation) -> io::Result<Value> {
        let (reply, receiver) = mpsc::sync_channel(1);
        let deadline = Instant::now() + REQUEST_TIMEOUT;
        if !(self.submit)(Request {
            operation,
            reply,
            deadline,
        }) {
            return Err(io::Error::other("UI dispatcher unavailable"));
        }
        loop {
            if self.stop.load(Ordering::Acquire) || Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "UI dispatcher unavailable",
                ));
            }
            match receiver.recv_timeout(Duration::from_millis(50)) {
                Ok(v) => return Ok(v),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => return Err(io::Error::other("UI dispatcher closed")),
            }
        }
    }
}

ferroui_base::ferro_thread_local! {
    /// The browsers of the servers of this UI thread, by server.
    static BROWSERS: RefCell<HashMap<u64, Weak<RefCell<Browser>>>> = RefCell::new(HashMap::new());
}
static NEXT_SERVER: AtomicU64 = AtomicU64::new(1);

/// Runs a request on the UI thread, where the transport posted it. A command that runs a nested
/// dispatcher frame (a modal drag loop, a synchronous wait) still holds the browser: a request
/// that arrives inside it waits for a timer tick and tries again.
fn run(server: u64, port: u16, request: Request) {
    if Instant::now() >= request.deadline {
        return;
    }
    let Some(browser) = BROWSERS.with(|b| b.borrow().get(&server).and_then(Weak::upgrade)) else {
        return;
    };
    if browser.try_borrow_mut().is_err() {
        let request = RefCell::new(Some(request));
        DispatcherTimer::run_once(
            move || {
                if let Some(request) = request.borrow_mut().take() {
                    run(server, port, request);
                }
            },
            Duration::from_millis(10),
            DispatcherPriority::BACKGROUND,
        )
        .detach();
        return;
    }
    let (is_message, is_poll, req_id, req_session) = match &request.operation {
        Operation::Message(_, raw) => {
            let parsed = serde_json::from_str::<Value>(raw).ok();
            let id = parsed
                .as_ref()
                .map(|v| v["id"].clone())
                .unwrap_or(Value::Null);
            let session = parsed
                .as_ref()
                .and_then(|v| v["sessionId"].as_str())
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            (true, false, id, session)
        }
        Operation::Poll(_) => (false, true, Value::Null, None),
        _ => (false, false, Value::Null, None),
    };
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match request.operation {
        Operation::List => browser.borrow_mut().discovery(port),
        Operation::Connect(target) => match browser.borrow_mut().connect(target.as_deref()) {
            Ok(id) => json!({"connection":id}),
            Err(e) => json!({"error":e}),
        },
        Operation::Message(id, message) => {
            json!(Browser::handle_reentrant(&browser, id, &message))
        }
        Operation::Poll(id) => json!(browser.borrow_mut().poll(id)),
        Operation::Disconnect(id) => {
            browser.borrow_mut().disconnect(id);
            Value::Null
        }
    }));
    let value = match outcome {
        Ok(v) => v,
        Err(_) => {
            if is_message {
                let mut err =
                    json!({"id":req_id,"error":{"code":-32603,"message":"Internal UI thread error"}});
                if let Some(session) = req_session {
                    err["sessionId"] = json!(session);
                }
                Value::Array(vec![err])
            } else if is_poll {
                json!([])
            } else {
                json!({"error":"Internal UI thread error","status":500})
            }
        }
    };
    let _ = request.reply.send(value);
}

/// An explicitly started localhost listener. Keep the handle on the UI thread for the lifetime
/// of the endpoint. Dropping it stops the listener, closes clients and removes highlights/logging.
/// The UI thread does work only for the requests of clients: each is posted to its dispatcher.
pub struct DevToolsServer {
    id: u64,
    address: SocketAddr,
    browser: Rc<RefCell<Browser>>,
    stop: Arc<AtomicBool>,
    sockets: Arc<Mutex<HashMap<u64, TcpStream>>>,
    worker: Option<JoinHandle<()>>,
}
impl DevToolsServer {
    /// Start on 127.0.0.1. Port zero requests an available port. Must run on the UI thread after
    /// platform setup; windows opened later are discovered automatically.
    pub fn start(port: u16) -> io::Result<Self> {
        Self::with_browser(port, Browser::new())
    }
    /// Starts a [`DevToolsServer`] when `FERROUI_CDP_PORT` is set in the environment (`0` selects
    /// a free loopback port). Returns `None` when the variable is unset or empty.
    pub fn start_from_env() -> Option<io::Result<Self>> {
        let value = std::env::var("FERROUI_CDP_PORT").ok()?;
        let trimmed = value.trim();
        if trimmed.is_empty() {
            return None;
        }
        match trimmed.parse::<u16>() {
            Ok(port) => Some(Self::start(port)),
            Err(e) => Some(Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("FERROUI_CDP_PORT must be a valid port (0..=65535): {e}"),
            ))),
        }
    }
    pub fn with_browser(port: u16, browser: Browser) -> io::Result<Self> {
        let dispatcher = Dispatcher::ui_thread();
        dispatcher.verify_access();
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        listener.set_nonblocking(true)?;
        let address = listener.local_addr()?;
        let browser = Rc::new(RefCell::new(browser));
        let id = NEXT_SERVER.fetch_add(1, Ordering::Relaxed);
        BROWSERS.with(|b| b.borrow_mut().insert(id, Rc::downgrade(&browser)));
        let stop = Arc::new(AtomicBool::new(false));
        let port = address.port();
        let transport = Transport {
            submit: Arc::new(move |request| {
                dispatcher.post(
                    move || run(id, port, request),
                    DispatcherPriority::BACKGROUND,
                );
                true
            }),
            stop: stop.clone(),
        };
        let sockets = Arc::new(Mutex::new(HashMap::new()));
        let active = sockets.clone();
        let worker = thread::Builder::new()
            .name("ferroui-cdp".into())
            .spawn(move || {
                let mut workers: Vec<JoinHandle<()>> = Vec::new();
                let mut next = 1;
                while !transport.stop.load(Ordering::Acquire) {
                    let mut index = 0;
                    while index < workers.len() {
                        if workers[index].is_finished() {
                            let _ = workers.swap_remove(index).join();
                        } else {
                            index += 1;
                        }
                    }
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let _ = stream.set_nodelay(true);
                            if workers.len() >= MAX_CLIENTS {
                                let _ = stream.shutdown(Shutdown::Both);
                                continue;
                            }
                            let id = next;
                            next += 1;
                            if let Ok(clone) = stream.try_clone() {
                                active
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .insert(id, clone);
                            }
                            if transport.stop.load(Ordering::Acquire) {
                                active
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .remove(&id);
                                let _ = stream.shutdown(Shutdown::Both);
                                break;
                            }
                            let active = active.clone();
                            let transport = transport.clone();
                            workers.push(thread::spawn(move || {
                                if let Err(error) = serve(stream, address.port(), &transport) {
                                    if std::env::var_os("FERROUI_CDP_TRACE").is_some() {
                                        eprintln!("CDP connection: {error}");
                                    }
                                }
                                active
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .remove(&id);
                            }));
                        }
                        // A connection reset before it was accepted, or descriptors running out,
                        // fails this accept only; the listener stays.
                        Err(_) => thread::sleep(Duration::from_millis(10)),
                    }
                }
                for worker in workers {
                    let _ = worker.join();
                }
            })?;
        Ok(Self {
            id,
            address,
            browser,
            stop,
            sockets,
            worker: Some(worker),
        })
    }
    pub fn local_addr(&self) -> SocketAddr {
        self.address
    }
    /// Register a window from a custom lifetime, on the UI thread.
    pub fn register(&self, root: &ferroui_base::Ref<ferroui_controls::TopLevel>) -> String {
        self.browser.borrow_mut().register(root)
    }
}
impl Drop for DevToolsServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        BROWSERS.with(|b| b.borrow_mut().remove(&self.id));
        for socket in self
            .sockets
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
        {
            let _ = socket.shutdown(Shutdown::Both);
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

struct PrefixedStream {
    prefix: Cursor<Vec<u8>>,
    stream: TcpStream,
}
impl Read for PrefixedStream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.prefix.position() < (self.prefix.get_ref().len() as u64) {
            self.prefix.read(buffer)
        } else {
            self.stream.read(buffer)
        }
    }
}
impl Write for PrefixedStream {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.stream.write(buffer)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|pos| pos + 4)
}

fn serve(mut stream: TcpStream, port: u16, transport: &Transport) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_millis(200)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    let mut header = Vec::with_capacity(512);
    let mut chunk = [0u8; 4096];
    // The whole head within a deadline, not only each read, so slow clients cannot hold slots.
    let started = Instant::now();
    let header_end = loop {
        if let Some(end) = find_header_end(&header) {
            break end;
        }
        if transport.stop.load(Ordering::Acquire) {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Server stopping",
            ));
        }
        if header.len() >= 16 * 1024 {
            return http(&mut stream, 431, json!({"error":"Headers too large"}));
        }
        if started.elapsed() > Duration::from_secs(5) {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "Request head too slow",
            ));
        }
        let max_read = (16 * 1024 - header.len()).min(chunk.len());
        match stream.read(&mut chunk[..max_read]) {
            Ok(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "EOF while reading request head",
                ));
            }
            Ok(n) => header.extend_from_slice(&chunk[..n]),
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) => {}
            Err(e) => return Err(e),
        }
    };
    let text = std::str::from_utf8(&header[..header_end]).map_err(io::Error::other)?;
    let mut lines = text.split("\r\n");
    let mut start = lines.next().unwrap_or("").split_whitespace();
    let method = start.next().unwrap_or("");
    let raw_target = start.next().unwrap_or("");
    let path = raw_target
        .split('?')
        .next()
        .unwrap_or("")
        .trim_end_matches('/');
    if method != "GET" {
        return http(&mut stream, 405, json!({"error":"GET required"}));
    }
    let mut headers: HashMap<String, String> = HashMap::new();
    for line in lines.filter(|l| !l.is_empty()) {
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| io::Error::other("Malformed header"))?;
        let key = name.trim().to_ascii_lowercase();
        let val = value.trim();
        if let Some(existing) = headers.get_mut(&key) {
            if key == "host" || key == "content-length" {
                return http(&mut stream, 400, json!({"error":"Duplicate header"}));
            }
            existing.push_str(", ");
            existing.push_str(val);
        } else {
            headers.insert(key, val.to_owned());
        }
    }
    // Reject DNS rebinding and browser pages attempting to operate a local UI.
    let allowed_hosts = [
        format!("127.0.0.1:{port}"),
        format!("localhost:{port}"),
        format!("[::1]:{port}"),
    ];
    if !headers
        .get("host")
        .is_some_and(|h| allowed_hosts.iter().any(|a| h.eq_ignore_ascii_case(a)))
    {
        return http(&mut stream, 403, json!({"error":"Invalid Host"}));
    }
    if headers
        .get("origin")
        .is_some_and(|o| o != "devtools://devtools" && o != "chrome-devtools://devtools")
    {
        return http(&mut stream, 403, json!({"error":"Origin is not allowed"}));
    }
    if headers
        .get("upgrade")
        .is_some_and(|v| v.eq_ignore_ascii_case("websocket"))
    {
        let target = if path == "/devtools/browser" {
            None
        } else if let Some(id) = path
            .strip_prefix("/devtools/page/")
            .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        {
            Some(id.to_owned())
        } else {
            return http(
                &mut stream,
                404,
                json!({"error":"Unknown WebSocket target"}),
            );
        };
        let result = transport.request(Operation::Connect(target))?;
        let Some(connection) = result["connection"].as_u64() else {
            let status = if result["status"].as_u64() == Some(500) {
                500
            } else {
                404
            };
            return http(&mut stream, status, result);
        };
        struct DisconnectGuard<'a> {
            connection: u64,
            transport: &'a Transport,
        }
        impl Drop for DisconnectGuard<'_> {
            fn drop(&mut self) {
                // Always release UI-side session state, even after an unsuccessful handshake or
                // socket configuration error.
                let _ = self
                    .transport
                    .request(Operation::Disconnect(self.connection));
            }
        }
        let _disconnect_guard = DisconnectGuard {
            connection,
            transport,
        };
        let stream = PrefixedStream {
            prefix: Cursor::new(header),
            stream,
        };
        let config = WebSocketConfig::default()
            .max_message_size(Some(MAX_MESSAGE))
            .max_frame_size(Some(MAX_MESSAGE));
        match tungstenite::accept_with_config(stream, Some(config)) {
            Ok(mut socket) => {
                socket
                    .get_mut()
                    .stream
                    .set_read_timeout(Some(Duration::from_millis(100)))?;
                websocket(&mut socket, connection, transport)
            }
            Err(e) => Err(io::Error::other(e.to_string())),
        }
    } else {
        match path {
            "/json" | "/json/list" => match transport.request(Operation::List) {
                Ok(list) if list.is_array() => http(&mut stream, 200, list),
                Ok(err) => http(&mut stream, 500, err),
                Err(_) => http(
                    &mut stream,
                    503,
                    json!({"error":"The UI thread did not answer"}),
                ),
            },
            "/json/version" => http(&mut stream, 200, Browser::version(port)),
            "/json/protocol" => http_raw(&mut stream, 200, include_str!("protocol.json")),
            _ => http(&mut stream, 404, json!({"error":"Unknown endpoint"})),
        }
    }
}
fn http_raw(stream: &mut TcpStream, status: u16, body: &str) -> io::Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "Error",
    };
    write!(
        stream,
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json; charset=UTF-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n{body}",
        body.len()
    )?;
    stream.flush()
}
fn http(stream: &mut TcpStream, status: u16, body: Value) -> io::Result<()> {
    http_raw(stream, status, &body.to_string())
}
fn send(socket: &mut WebSocket<PrefixedStream>, messages: Value) -> io::Result<()> {
    if let Some(messages) = messages.as_array() {
        for message in messages {
            socket
                .send(Message::Text(message.to_string().into()))
                .map_err(|e| io::Error::other(e.to_string()))?;
        }
    }
    Ok(())
}
fn websocket(
    socket: &mut WebSocket<PrefixedStream>,
    connection: u64,
    transport: &Transport,
) -> io::Result<()> {
    let mut last_poll = Instant::now();
    while !transport.stop.load(Ordering::Acquire) {
        match socket.read() {
            Ok(Message::Text(message)) => send(
                socket,
                transport.request(Operation::Message(connection, message.to_string()))?,
            )?,
            Ok(Message::Close(_)) => {
                let _ = socket.flush();
                break;
            }
            Ok(Message::Ping(_)) => {
                socket
                    .flush()
                    .map_err(|e| io::Error::other(e.to_string()))?;
            }
            Ok(Message::Binary(_)) => return Err(io::Error::other("CDP expects text frames")),
            Ok(_) => {}
            Err(tungstenite::Error::Io(e))
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) => {}
            Err(e) => return Err(io::Error::other(e.to_string())),
        }
        if last_poll.elapsed() >= Duration::from_millis(100) {
            send(socket, transport.request(Operation::Poll(connection))?)?;
            last_poll = Instant::now();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn endpoint() -> (
        SocketAddr,
        JoinHandle<()>,
        Arc<AtomicBool>,
        mpsc::Receiver<Request>,
    ) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let address = listener.local_addr().unwrap();
        let (sender, receiver) = mpsc::sync_channel(128);
        let stop = Arc::new(AtomicBool::new(false));
        let transport = Transport {
            submit: Arc::new(move |request| sender.try_send(request).is_ok()),
            stop: stop.clone(),
        };
        let worker = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let _ = serve(stream, address.port(), &transport);
        });
        (address, worker, stop, receiver)
    }
    fn get(path: &str, headers: &str) -> String {
        let (address, worker, _, _receiver) = endpoint();
        let mut stream = TcpStream::connect(address).unwrap();
        write!(
            stream,
            "GET {path} HTTP/1.1\r\nHost: {address}\r\n{headers}\r\n"
        )
        .unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        worker.join().unwrap();
        response
    }
    #[test]
    fn http_discovery_protocol_and_origin_rejection() {
        let version = get("/json/version", "");
        assert!(version.starts_with("HTTP/1.1 200"));
        assert!(version.contains("webSocketDebuggerUrl"));
        let schema = get("/json/protocol", "");
        assert!(schema.contains("getDocument"));
        assert!(schema.contains("dispatchMouseEvent"));
        assert!(get("/missing", "").starts_with("HTTP/1.1 404"));
        assert!(get("/json/version", "Origin: https://example.org\r\n").starts_with("HTTP/1.1 403"));
        let (address, worker, _, _receiver) = endpoint();
        let mut stream = TcpStream::connect(address).unwrap();
        write!(
            stream,
            "GET /json/version HTTP/1.1\r\nHost: attacker.example:{}\r\n\r\n",
            address.port()
        )
        .unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        assert!(response.starts_with("HTTP/1.1 403"));
        worker.join().unwrap();
    }
    #[test]
    fn websocket_round_trip_and_disconnect_release_ui_session() {
        let (address, worker, stop, receiver) = endpoint();
        let ui = thread::spawn(move || {
            let request = receiver.recv().unwrap();
            assert!(matches!(request.operation, Operation::Connect(None)));
            request.reply.send(json!({"connection":7})).unwrap();
            let request = receiver.recv().unwrap();
            let Operation::Message(id, message) = request.operation else {
                panic!("expected command")
            };
            assert_eq!(id, 7);
            assert_eq!(
                serde_json::from_str::<Value>(&message).unwrap()["method"],
                "DOM.getDocument"
            );
            request
                .reply
                .send(json!([{"id":1,"result":{"root":{"nodeId":1}}}]))
                .unwrap();
            loop {
                let request = receiver.recv().unwrap();
                match request.operation {
                    Operation::Disconnect(7) => {
                        request.reply.send(Value::Null).unwrap();
                        break;
                    }
                    Operation::Poll(7) => request.reply.send(json!([])).unwrap(),
                    _ => panic!("unexpected operation"),
                }
            }
        });
        let (mut ws, _) = tungstenite::connect(format!("ws://{address}/devtools/browser")).unwrap();
        ws.send(Message::Text(
            r#"{"id":1,"method":"DOM.getDocument"}"#.into(),
        ))
        .unwrap();
        let response = ws.read().unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(response.to_text().unwrap()).unwrap()["result"]["root"]
                ["nodeId"],
            1
        );
        ws.close(None).unwrap();
        let _ = ws.read();
        worker.join().unwrap();
        ui.join().unwrap();
        stop.store(true, Ordering::Relaxed);
    }
}
