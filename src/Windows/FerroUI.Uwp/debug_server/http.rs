use super::gamepad::NEUTRAL;
use super::{health, inject, neutral, on_ui, pages, state, uwp_log, GamepadReading, WorkerState};
use ferroui_base::threading::Dispatcher;
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};

const PRESS_MS: u64 = 80;
const MAX_COMMAND_MS: u64 = 30_000;
const MAX_HEADER_BYTES: usize = 4096;
const IO_TIMEOUT: Duration = Duration::from_secs(2);

const USAGE: &str = "\
GET /press?b=<buttons>[&ms=80]
GET /hold?b=<buttons>&ms=<duration>
GET /seq?s=<buttons-or-wait:ms>;<step>...
GET /stick?lx=&ly=&rx=&ry=&lt=&rt=&ms=<duration>
GET /release, /state, /pages, /health
Buttons: a,b,x,y,up,down,left,right,menu,view,lb,rb,ls,rs (comma-separated).
Sticks: -1..1. Triggers: 0..1. Omitted axes are zero.
Durations: 1..30000 ms (also the total limit for a sequence).
";

const OK: &str = "200 OK";
const BAD_REQUEST: &str = "400 Bad Request";
const UNAVAILABLE: &str = "503 Service Unavailable";

struct Response {
    status: &'static str,
    content_type: &'static str,
    body: String,
}

impl Response {
    fn text(status: &'static str, body: impl Into<String>) -> Self {
        Self {
            status,
            content_type: "text/plain; charset=utf-8",
            body: body.into(),
        }
    }

    fn json(value: Value) -> Self {
        Self {
            status: OK,
            content_type: "application/json",
            body: value.to_string(),
        }
    }
}

pub(super) fn serve(mut stream: TcpStream, dispatcher: &Dispatcher, worker: &WorkerState) {
    let mut endpoint = "invalid request";
    let request = request_target(&mut stream);
    let mut response = match request.as_deref() {
        Ok(target) => route(dispatcher, worker, target, &mut endpoint),
        Err(error) => bad_request(error),
    };

    // Always release before answering, even if reading, parsing or injection
    // failed. The host's panic hook handles the abort profile separately.
    if let Err(error) = on_ui(dispatcher, neutral)
        .map_err(String::from)
        .and_then(|result| result)
    {
        uwp_log::warn(&format!(
            "debug server: neutral after {endpoint} failed: {error}"
        ));
        if response.status == OK {
            response = Response::text(UNAVAILABLE, format!("{error}\n"));
        }
    }
    uwp_log::info(&format!("debug server: {endpoint} -> {}", response.status));

    if stream.set_write_timeout(Some(IO_TIMEOUT)).is_ok() {
        let _ = write!(
            stream,
            "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n{}",
            response.status,
            response.content_type,
            response.body.len(),
            response.body,
        );
    }
}

fn request_target(stream: &mut TcpStream) -> Result<String, &'static str> {
    // Winsock can inherit the listener's nonblocking mode on accept.
    stream
        .set_nonblocking(false)
        .map_err(|_| "cannot set socket mode")?;
    let deadline = Instant::now() + IO_TIMEOUT;
    let mut request = [0; MAX_HEADER_BYTES];
    let mut received = 0;
    while received < request.len() {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err("request timed out");
        }
        stream
            .set_read_timeout(Some(remaining))
            .map_err(|_| "cannot set read timeout")?;
        let count = stream
            .read(&mut request[received..])
            .map_err(|_| "cannot read request")?;
        if count == 0 {
            return Err("incomplete request");
        }
        received += count;
        if request[..received]
            .windows(4)
            .any(|bytes| bytes == b"\r\n\r\n")
        {
            let text = std::str::from_utf8(&request[..received])
                .map_err(|_| "invalid request encoding")?;
            let mut words = text
                .lines()
                .next()
                .ok_or("missing request line")?
                .split_ascii_whitespace();
            return match (words.next(), words.next(), words.next(), words.next()) {
                (Some("GET"), Some(target), Some("HTTP/1.1"), None) => Ok(target.to_owned()),
                _ => Err("expected an HTTP/1.1 GET"),
            };
        }
    }
    Err("request headers exceed 4096 bytes")
}

type Snapshot = fn() -> Option<Value>;

fn route(
    dispatcher: &Dispatcher,
    worker: &WorkerState,
    target: &str,
    endpoint: &mut &'static str,
) -> Response {
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let result = match path {
        "/health" | "/state" | "/pages" | "/release" => {
            let (name, snapshot): (_, Option<Snapshot>) = match path {
                "/health" => ("/health", Some(health)),
                "/state" => ("/state", Some(state)),
                "/pages" => ("/pages", Some(pages)),
                _ => ("/release", None),
            };
            *endpoint = name;
            if !query.is_empty() {
                return bad_request("this endpoint takes no parameters");
            }
            return match snapshot {
                Some(snapshot) => match on_ui(dispatcher, snapshot) {
                    Ok(Some(value)) => Response::json(value),
                    _ => Response::text(UNAVAILABLE, "the UWP view is unavailable\n"),
                },
                // serve() sends the neutral reading for every request.
                None => match on_ui(dispatcher, health) {
                    Ok(Some(value)) if value["gamepad_injection"] == true => {
                        Response::text(OK, "ok\n")
                    }
                    _ => Response::text(UNAVAILABLE, "gamepad injection unavailable\n"),
                },
            };
        }
        "/press" => {
            *endpoint = "/press";
            query_params(query).and_then(|params| press(params, Some(PRESS_MS)))
        }
        "/hold" => {
            *endpoint = "/hold";
            query_params(query).and_then(|params| press(params, None))
        }
        "/stick" => {
            *endpoint = "/stick";
            query_params(query).and_then(stick)
        }
        "/seq" => {
            *endpoint = "/seq";
            query_params(query).and_then(sequence)
        }
        _ => {
            *endpoint = "unknown endpoint";
            return Response::text("404 Not Found", USAGE);
        }
    };
    match result {
        Ok(steps) => match execute(dispatcher, worker, steps) {
            Ok(()) => Response::text(OK, "ok\n"),
            Err(error) => Response::text(UNAVAILABLE, format!("{error}\n")),
        },
        Err(error) => bad_request(error),
    }
}

fn bad_request(error: &str) -> Response {
    Response::text(BAD_REQUEST, format!("{error}\n\n{USAGE}"))
}

fn query_params(query: &str) -> Result<BTreeMap<&str, String>, &'static str> {
    let mut params = BTreeMap::new();
    if query.is_empty() {
        return Ok(params);
    }
    for pair in query.split('&') {
        let (key, value) = pair.split_once('=').ok_or("expected key=value")?;
        if params.insert(key, decode(value)?).is_some() {
            return Err("duplicate query parameter");
        }
    }
    Ok(params)
}

fn decode(value: &str) -> Result<String, &'static str> {
    let mut bytes = value.bytes();
    let mut decoded = Vec::with_capacity(value.len());
    loop {
        let byte = match bytes.next() {
            Some(b'%') => {
                let mut hex = || bytes.next().and_then(|digit| (digit as char).to_digit(16));
                let high = hex().ok_or("invalid percent escape")?;
                let low = hex().ok_or("invalid percent escape")?;
                (high * 16 + low) as u8
            }
            Some(b'+') => b' ',
            Some(byte) => byte,
            None => break,
        };
        decoded.push(byte);
    }
    String::from_utf8(decoded).map_err(|_| "invalid UTF-8 in query")
}

fn buttons(value: &str) -> Result<GamepadReading, &'static str> {
    // Windows.Gaming.Input.GamepadButtons flags, in bit order.
    let names = [
        "menu", "view", "a", "b", "x", "y", "up", "down", "left", "right", "lb", "rb", "ls", "rs",
    ];
    let mut mask = 0;
    for button in value.split(',') {
        let index = names
            .iter()
            .position(|name| button.trim().eq_ignore_ascii_case(name))
            .ok_or("unknown or empty button")?;
        mask |= 1 << index;
    }
    Ok(GamepadReading {
        buttons: mask,
        ..NEUTRAL
    })
}

fn duration(value: &str) -> Result<u64, &'static str> {
    value
        .parse::<u64>()
        .ok()
        .filter(|ms| (1..=MAX_COMMAND_MS).contains(ms))
        .ok_or("duration must be in 1..30000 ms")
}

#[derive(Clone, Copy)]
enum Step {
    Hold(GamepadReading, u64),
    Wait(u64),
}

fn press(
    mut params: BTreeMap<&str, String>,
    default_ms: Option<u64>,
) -> Result<Vec<Step>, &'static str> {
    let reading = buttons(&params.remove("b").ok_or("missing b")?)?;
    let ms = read_duration(&mut params, default_ms)?;
    Ok(vec![Step::Hold(reading, ms)])
}

fn read_duration(
    params: &mut BTreeMap<&str, String>,
    default: Option<u64>,
) -> Result<u64, &'static str> {
    let value = params.remove("ms");
    if !params.is_empty() {
        return Err("unknown query parameter");
    }
    match value {
        Some(value) => duration(&value),
        None => default.ok_or("missing ms"),
    }
}

fn stick(mut params: BTreeMap<&str, String>) -> Result<Vec<Step>, &'static str> {
    let mut axis = |key, min| match params.remove(key) {
        None => Ok(0.0),
        Some(value) => value
            .parse::<f64>()
            .ok()
            .filter(|value| (min..=1.0).contains(value))
            .ok_or("axis value out of range"),
    };
    let reading = GamepadReading {
        left_thumbstick_x: axis("lx", -1.0)?,
        left_thumbstick_y: axis("ly", -1.0)?,
        right_thumbstick_x: axis("rx", -1.0)?,
        right_thumbstick_y: axis("ry", -1.0)?,
        left_trigger: axis("lt", 0.0)?,
        right_trigger: axis("rt", 0.0)?,
        ..NEUTRAL
    };
    let ms = read_duration(&mut params, None)?;
    Ok(vec![Step::Hold(reading, ms)])
}

fn sequence(mut params: BTreeMap<&str, String>) -> Result<Vec<Step>, &'static str> {
    let value = params.remove("s").ok_or("missing s")?;
    if !params.is_empty() {
        return Err("unknown query parameter");
    }
    let mut total = 0;
    let mut steps = Vec::new();
    for step in value.split(';') {
        if let Some(ms) = step.strip_prefix("wait:") {
            let ms = duration(ms)?;
            steps.push(Step::Wait(ms));
            total += ms;
        } else {
            steps.push(Step::Hold(buttons(step)?, PRESS_MS));
            // A neutral interval gives Windows time to observe key-up before
            // another press, including two consecutive presses of the same key.
            steps.push(Step::Wait(PRESS_MS));
            total += 2 * PRESS_MS;
        }
        if total > MAX_COMMAND_MS {
            return Err("sequence exceeds 30000 ms");
        }
    }
    Ok(steps)
}

fn execute(dispatcher: &Dispatcher, worker: &WorkerState, steps: Vec<Step>) -> Result<(), String> {
    let generation = worker.generation.load(Ordering::Acquire);
    let wait = |ms| {
        let deadline = Instant::now() + Duration::from_millis(ms);
        loop {
            if worker.generation.load(Ordering::Acquire) != generation {
                return Err("input command canceled by application suspension or exit");
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Ok(());
            }
            thread::sleep(remaining.min(Duration::from_millis(50)));
        }
    };

    let last = steps.len().saturating_sub(1);
    for (index, step) in steps.into_iter().enumerate() {
        match step {
            Step::Hold(reading, ms) => {
                on_ui(dispatcher, move || inject(reading, generation))??;
                wait(ms)?;
                if index != last {
                    on_ui(dispatcher, neutral)??;
                }
            }
            Step::Wait(ms) => wait(ms)?,
        }
    }
    Ok(())
}
