use crate::Client;
use ferroui_base::logging::LogEventLevel;
use ferroui_inspect::{LogCapture, RuntimeEvents};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering},
        Arc, Mutex,
    },
};
pub const VERSION: &str = "2025-11-25";
pub const VERSIONS: &[&str] = &[VERSION, "2025-06-18", "2025-03-26"];
/// The one version that has JSON-RPC batches; later versions removed them.
pub const BATCH_VERSION: &str = "2025-03-26";
pub const TREE_URI: &str = "ferroui://tree";
pub const TREE_VISUAL_URI: &str = "ferroui://tree/visual";
pub const TREE_LOGICAL_URI: &str = "ferroui://tree/logical";
pub const TREE_COMBINED_URI: &str = "ferroui://tree/combined";
pub const WINDOWS_URI: &str = "ferroui://windows";
pub const LOG_URI: &str = "ferroui://logs";
pub const EVENTS_URI: &str = "ferroui://events";
pub const STUDIO_DOCUMENT_URI: &str = "ferroui://studio/document";
pub const STUDIO_HISTORY_URI: &str = "ferroui://studio/history";

const KNOWN_RESOURCES: &[(&str, &str)] = &[
    (TREE_URI, "Current visual tree"),
    (TREE_VISUAL_URI, "Current visual tree"),
    (TREE_LOGICAL_URI, "Current logical tree"),
    (TREE_COMBINED_URI, "Combined visual and logical semantic tree"),
    (WINDOWS_URI, "Live application windows"),
    (LOG_URI, "Diagnostic log"),
    (EVENTS_URI, "Sequenced runtime and Designer Studio events"),
    (STUDIO_DOCUMENT_URI, "Active Designer Studio document and runtime mapping"),
    (STUDIO_HISTORY_URI, "Active Designer Studio undo/redo history"),
];

fn is_known_resource(uri: &str) -> bool {
    KNOWN_RESOURCES.iter().any(|(known, _)| *known == uri)
}

/// How many cancellations of requests that have not arrived yet a session remembers.
const EARLY_CANCELLATIONS: usize = 64;
#[derive(Default)]
pub struct Session {
    state: AtomicU8,
    pub stream_open: AtomicBool,
    requests: Mutex<HashMap<String, Arc<AtomicBool>>>,
    /// Cancellations whose request had not been registered when they arrived: a client may
    /// cancel a request that is still on its way to a worker.
    cancelled: Mutex<VecDeque<String>>,
    version: Mutex<Option<String>>,
    pub log_level: Mutex<Option<String>>,
    subscriptions: Mutex<HashSet<String>>,
    event_cursor: AtomicU64,
    event_cursor_initialized: AtomicBool,
}
impl Session {
    pub fn close(&self) {
        self.state.store(3, Ordering::Release);
        for flag in self.requests.lock().unwrap().values() {
            flag.store(true, Ordering::Release);
        }
    }
    pub fn is_closed(&self) -> bool {
        self.state.load(Ordering::Acquire) == 3
    }
    /// Whether the negotiated version accepts JSON-RPC batches (arrays of messages).
    pub fn accepts_batches(&self) -> bool {
        self.version.lock().unwrap().as_deref() == Some(BATCH_VERSION)
    }
    /// A message or, for the version that has them, a batch: the responses of a batch are an
    /// array, and a batch of notifications has none.
    pub fn handle_message(&self, client: &Client, message: Value) -> Option<Value> {
        let Value::Array(batch) = message else {
            return self.handle(client, message);
        };
        if batch.is_empty() || !self.accepts_batches() {
            return Some(error(Value::Null, -32600, "Invalid Request"));
        }
        if batch.iter().any(|m| m["method"] == "initialize") {
            return Some(error(
                Value::Null,
                -32600,
                "initialize cannot be part of a batch",
            ));
        }
        let responses: Vec<_> = batch
            .into_iter()
            .filter_map(|m| self.handle(client, m))
            .collect();
        (!responses.is_empty()).then_some(Value::Array(responses))
    }
    pub fn handle(&self, client: &Client, message: Value) -> Option<Value> {
        if !message.is_object()
            || message["jsonrpc"] != "2.0"
            || !message["method"].is_string()
            || message
                .get("id")
                .is_some_and(|id| !id.is_string() && !id.is_number())
        {
            return Some(error(Value::Null, -32600, "Invalid Request"));
        }
        let method = message["method"].as_str().unwrap();
        let params = message.get("params").cloned().unwrap_or_else(|| json!({}));
        if method.starts_with("notifications/") {
            if let Some(id) = message.get("id") {
                return Some(error(id.clone(), -32600, "Notifications have no id"));
            }
        }
        if method == "notifications/cancelled" {
            let key = params["requestId"].to_string();
            let requests = self.requests.lock().unwrap();
            if let Some(flag) = requests.get(&key) {
                flag.store(true, Ordering::Release);
            } else {
                let mut cancelled = self.cancelled.lock().unwrap();
                if cancelled.len() == EARLY_CANCELLATIONS {
                    cancelled.pop_front();
                }
                cancelled.push_back(key);
            }
            return None;
        }
        if method == "notifications/initialized" {
            let _ = self
                .state
                .compare_exchange(1, 2, Ordering::AcqRel, Ordering::Acquire);
            return None;
        }
        let id = message.get("id")?.clone(); // Notifications never execute tools.
        if !params.is_object() {
            return Some(error(id, -32602, "params must be an object"));
        }
        if method != "initialize" && method != "ping" && self.state.load(Ordering::Acquire) != 2 {
            return Some(error(id, -32000, "Initialize the session first"));
        }
        let result = match method {
            "initialize" => {
                if !params["protocolVersion"].is_string() {
                    return Some(error(id, -32602, "protocolVersion required"));
                }
                if self
                    .state
                    .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire)
                    .is_err()
                {
                    return Some(error(id, -32600, "Session already initialized"));
                }
                let requested = params["protocolVersion"].as_str().unwrap();
                let version = if VERSIONS.contains(&requested) {
                    requested
                } else {
                    VERSION
                };
                *self.version.lock().unwrap() = Some(version.to_owned());
                if client.service.is_some() {
                    return Some(
                        json!({"jsonrpc":"2.0","id":id,"result":{"protocolVersion":version,"capabilities":{"tools":{}},"serverInfo":{"name":"ferroui-mcp-service","version":env!("CARGO_PKG_VERSION")},"instructions":"Application service. Only its advertised tools are available; each service validates its own identities and access policies."}}),
                    );
                }
                let mut result = json!({"protocolVersion":version,"capabilities":{"tools":{},"resources":{"subscribe":true,"listChanged":false},"logging":{}},"serverInfo":{"name":"ferroui-mcp","version":env!("CARGO_PKG_VERSION")},"instructions":"Inspect and drive a running FerroUI application, capture live ProGPU/compositor framebuffers, and apply transactional diffs to Designer Studio documents with full undo history. Property/document writes and input require explicit application permissions. IDs expire when their objects are destroyed."});
                if let Some(instance) = &client.inspector_instance {
                    result["_meta"] = json!({
                        "org.ferroui/inspector": { "pid": std::process::id(), "instance": instance }
                    });
                }
                result
            }
            "ping" => json!({}),
            "tools/list" => json!({"tools":client.tools()}),
            "resources/list" => {
                if client.service.is_some() {
                    json!({"resources":[]})
                } else {
                    let resources: Vec<Value> = KNOWN_RESOURCES
                        .iter()
                        .map(|(uri, name)| {
                            json!({"uri":uri,"name":name,"mimeType":"application/json"})
                        })
                        .collect();
                    json!({"resources":resources})
                }
            }
            "resources/templates/list" => json!({"resourceTemplates":[]}),
            "resources/subscribe" => {
                if client.service.is_some() {
                    return Some(error(
                        id,
                        -32601,
                        "Resource subscriptions are not exposed by this application service",
                    ));
                }
                let Some(uri) = params["uri"].as_str() else {
                    return Some(error(id, -32602, "Resource uri required"));
                };
                if !is_known_resource(uri) {
                    return Some(error(id, -32002, "Unknown resource"));
                }
                let mut subs = self.subscriptions.lock().unwrap();
                let was_empty = subs.is_empty();
                let first_init = !self
                    .event_cursor_initialized
                    .swap(true, Ordering::AcqRel);
                if first_init || was_empty {
                    self.event_cursor
                        .store(RuntimeEvents::latest_sequence(), Ordering::Release);
                }
                subs.insert(uri.to_owned());
                json!({})
            }
            "resources/unsubscribe" => {
                if client.service.is_some() {
                    return Some(error(
                        id,
                        -32601,
                        "Resource subscriptions are not exposed by this application service",
                    ));
                }
                let Some(uri) = params["uri"].as_str() else {
                    return Some(error(id, -32602, "Resource uri required"));
                };
                self.subscriptions.lock().unwrap().remove(uri);
                json!({})
            }
            "logging/setLevel" => {
                if client.service.is_some() {
                    return Some(error(
                        id,
                        -32601,
                        "Logging is not exposed by this application service",
                    ));
                }
                let Some(level) = params["level"].as_str().filter(|s| {
                    [
                        "debug",
                        "info",
                        "notice",
                        "warning",
                        "error",
                        "critical",
                        "alert",
                        "emergency",
                    ]
                    .contains(s)
                }) else {
                    return Some(error(id, -32602, "Invalid log level"));
                };
                // The capture records from Information up unless a client asks for more.
                if level == "debug" {
                    LogCapture::capture_from(LogEventLevel::Verbose);
                }
                *self.log_level.lock().unwrap() = Some(level.to_owned());
                json!({})
            }
            "tools/call" | "resources/read" => {
                let (tool, args, uri) = if method == "resources/read" {
                    if client.service.is_some() {
                        return Some(error(id, -32002, "Unknown resource"));
                    }
                    let uri = params["uri"].as_str().unwrap_or("");
                    let (tool, read_args) = match uri {
                        TREE_URI | TREE_VISUAL_URI => ("get_tree", json!({"tree":"visual"})),
                        TREE_LOGICAL_URI => ("get_tree", json!({"tree":"logical"})),
                        TREE_COMBINED_URI => ("get_tree", json!({"tree":"combined"})),
                        WINDOWS_URI => ("list_windows", json!({})),
                        LOG_URI => ("get_logs", json!({})),
                        EVENTS_URI => ("get_runtime_events", json!({})),
                        STUDIO_DOCUMENT_URI => (
                            "studio_document",
                            json!({"include_source":true,"include_ast":true,"include_bindings":true}),
                        ),
                        STUDIO_HISTORY_URI => ("studio_history", json!({})),
                        _ => return Some(error(id, -32002, "Unknown resource")),
                    };
                    (tool, read_args, Some(uri))
                } else {
                    let Some(tool) = params["name"].as_str() else {
                        return Some(error(id, -32602, "Tool name required"));
                    };
                    if !client
                        .tools()
                        .iter()
                        .any(|t| t["name"].as_str() == Some(tool))
                    {
                        return Some(error(id, -32602, &format!("Unknown tool: {tool}")));
                    }
                    let args = params
                        .get("arguments")
                        .cloned()
                        .unwrap_or_else(|| json!({}));
                    // Invalid arguments are a result of the tool, which the model can correct.
                    if let Err(e) = client.validate(tool, &args) {
                        return Some(
                            json!({"jsonrpc":"2.0","id":id,"result":{"content":[{"type":"text","text":e}],"isError":true}}),
                        );
                    }
                    (tool, args, None)
                };
                let flag = Arc::new(AtomicBool::new(false));
                let key = id.to_string();
                {
                    let mut requests = self.requests.lock().unwrap();
                    if requests.contains_key(&key) {
                        return Some(error(id, -32600, "Duplicate in-flight request ID"));
                    }
                    let mut cancelled = self.cancelled.lock().unwrap();
                    if let Some(index) = cancelled.iter().position(|k| *k == key) {
                        cancelled.remove(index);
                        flag.store(true, Ordering::Release);
                    }
                    requests.insert(key.clone(), flag.clone());
                }
                let result = client.call(tool, args, &flag);
                self.requests.lock().unwrap().remove(&key);
                match result {
                    Ok(value) => {
                        if let Some(uri) = uri {
                            json!({"contents":[{"uri":uri,"mimeType":"application/json","text":value.to_string()}]})
                        } else if tool == "screenshot" && client.service.is_none() {
                            json!({"content":[{"type":"image","mimeType":"image/png","data":value["data"]}],"isError":false})
                        } else if matches!(
                            value["mimeType"].as_str(),
                            Some("image/png" | "image/jpeg")
                        ) && value["data"].is_string()
                        {
                            native_image_result(value)
                        } else {
                            json!({"content":[{"type":"text","text":value.to_string()}],"isError":false})
                        }
                    }
                    Err(e) => {
                        if uri.is_some() {
                            return Some(error(id, -32603, &e));
                        } else {
                            json!({"content":[{"type":"text","text":e}],"isError":true})
                        }
                    }
                }
            }
            _ => return Some(error(id, -32601, "Method not found")),
        };
        Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
    }
    /// The `notifications/message` of the log entries after `cursor`, at the session's level.
    pub fn logs(&self, cursor: &mut u64) -> Vec<Value> {
        let entries = LogCapture::since(cursor);
        let level = self.log_level.lock().unwrap().clone();
        let Some(level) = level else {
            return vec![];
        };
        let rank = |s: &str| match s {
            "debug" => 0,
            "info" => 1,
            "notice" => 2,
            "warning" => 3,
            "error" => 4,
            _ => 5,
        };
        entries
            .iter()
            .filter_map(|entry| {
                let severity = match entry.level {
                    LogEventLevel::Verbose | LogEventLevel::Debug => "debug",
                    LogEventLevel::Information => "info",
                    LogEventLevel::Warning => "warning",
                    LogEventLevel::Error => "error",
                    _ => "critical",
                };
                (rank(severity) >= rank(&level)).then(|| {
                    json!({"jsonrpc":"2.0","method":"notifications/message","params":{"level":severity,"logger":entry.area,"data":entry.to_json()}})
                })
            })
            .collect()
    }

    /// Pending `notifications/resources/updated` JSON-RPC notifications for this session's
    /// subscribed resource URIs since the previous drain.
    pub fn drain_resource_updates(&self) -> Vec<Value> {
        let subs = self.subscriptions.lock().unwrap().clone();
        if subs.is_empty() {
            return vec![];
        }
        let mut cursor = self.event_cursor.load(Ordering::Acquire);
        let events = RuntimeEvents::since(&mut cursor);
        self.event_cursor.store(cursor, Ordering::Release);
        if events.is_empty() {
            return vec![];
        }
        let mut notifications = Vec::new();
        for event in events {
            let mut matched_uris: Vec<&str> = Vec::new();
            if subs.contains(event.resource_uri.as_str()) {
                matched_uris.push(event.resource_uri.as_str());
            }
            if subs.contains(EVENTS_URI) && !matched_uris.contains(&EVENTS_URI) {
                matched_uris.push(EVENTS_URI);
            }
            if event.resource_uri == TREE_COMBINED_URI {
                for alias in [TREE_URI, TREE_VISUAL_URI, TREE_LOGICAL_URI] {
                    if subs.contains(alias) && !matched_uris.contains(&alias) {
                        matched_uris.push(alias);
                    }
                }
            }
            if event.kind.starts_with("document_") {
                for studio_uri in [
                    STUDIO_DOCUMENT_URI,
                    STUDIO_HISTORY_URI,
                    TREE_COMBINED_URI,
                    TREE_URI,
                    TREE_VISUAL_URI,
                    TREE_LOGICAL_URI,
                ] {
                    if subs.contains(studio_uri) && !matched_uris.contains(&studio_uri) {
                        matched_uris.push(studio_uri);
                    }
                }
            } else if event.kind.starts_with("studio_bridge_") {
                for studio_uri in [STUDIO_DOCUMENT_URI, STUDIO_HISTORY_URI] {
                    if subs.contains(studio_uri) && !matched_uris.contains(&studio_uri) {
                        matched_uris.push(studio_uri);
                    }
                }
            }
            for uri in matched_uris {
                notifications.push(json!({
                    "jsonrpc": "2.0",
                    "method": "notifications/resources/updated",
                    "params": {
                        "uri": uri,
                        "_meta": {
                            "sequence": event.sequence,
                            "kind": event.kind,
                            "timestampMs": event.timestamp_ms,
                            "payload": event.payload,
                        }
                    }
                }));
            }
        }
        notifications
    }
}

/// Native extension and framebuffer captures share the inspector's byte envelope while
/// retaining source, backend, and layout metadata beside the MCP image content block.
fn native_image_result(mut value: Value) -> Value {
    let mime = value["mimeType"]
        .as_str()
        .unwrap_or("image/png")
        .to_owned();
    let data = value.as_object_mut().unwrap().remove("data").unwrap();
    json!({
        "content":[
            {"type":"image","mimeType":mime,"data":data},
            {"type":"text","text":value.to_string()}
        ],
        "structuredContent":value,
        "isError":false
    })
}

pub fn error(id: Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

#[cfg(test)]
mod image_result_tests {
    use super::*;
    #[test]
    fn native_extension_image_preserves_metadata_without_repeating_base64() {
        let result = native_image_result(
            json!({"mimeType":"image/png","data":"cG5n","stage":3,"width":390,"height":844,"source_uri":"memory://image/View.xaml"}),
        );
        assert_eq!(result["content"][0]["type"], "image");
        assert_eq!(result["content"][0]["mimeType"], "image/png");
        assert_eq!(result["content"][0]["data"], "cG5n");
        assert_eq!(result["structuredContent"]["stage"], 3);
        assert!(result["structuredContent"].get("data").is_none());
        let text: Value =
            serde_json::from_str(result["content"][1]["text"].as_str().unwrap()).unwrap();
        assert_eq!(text, result["structuredContent"]);
    }

    #[test]
    fn native_image_result_preserves_jpeg_mime_type() {
        let result = native_image_result(
            json!({"mimeType":"image/jpeg","data":"anBn","backend":"ProGPU","live_gpu":true}),
        );
        assert_eq!(result["content"][0]["mimeType"], "image/jpeg");
        assert_eq!(result["content"][0]["data"], "anBn");
        assert_eq!(result["structuredContent"]["backend"], "ProGPU");
        assert_eq!(result["structuredContent"]["live_gpu"], true);
    }
}
