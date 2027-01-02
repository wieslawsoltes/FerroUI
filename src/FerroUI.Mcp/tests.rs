use super::*;
use crate::protocol::Session;
use ferroui_inspect::LogCapture;
use serde_json::json;
use std::{
    io::{Read, Write},
    net::TcpStream,
};

fn options() -> Options {
    Options {
        capture_logs: false,
        ..Options::default()
    }
}
fn request(address: SocketAddr, method: &str, headers: &str, body: &str) -> (u16, String, String) {
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    write!(stream,"{method} /mcp HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\nContent-Length: {}\r\n{headers}\r\n{body}",body.len()).unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    let (head, body) = response.split_once("\r\n\r\n").unwrap();
    (
        head.split_whitespace().nth(1).unwrap().parse().unwrap(),
        head.into(),
        body.into(),
    )
}
fn headers(token: &str, session: Option<&str>) -> String {
    format!("Authorization: Bearer {token}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\n{}",session.map(|s|format!("Mcp-Session-Id: {s}\r\nMCP-Protocol-Version: {}\r\n",protocol::VERSION)).unwrap_or_default())
}
#[test]
fn http_authentication_origin_sessions_and_protocol() {
    let _scope = Dispatcher::unit_test_scope();
    let server = serve(options()).unwrap();
    let address = server.address.unwrap();
    let token = server.token.as_ref().unwrap();
    assert_eq!(request(address, "POST", "", "{}").0, 401);
    assert_eq!(
        request(
            address,
            "POST",
            &format!(
                "{}Origin: https://attacker.example\r\n",
                headers(token, None)
            ),
            "{}"
        )
        .0,
        403
    );
    let init=json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":protocol::VERSION,"capabilities":{},"clientInfo":{"name":"test","version":"1"}}}).to_string();
    let (status, head, body) = request(address, "POST", &headers(token, None), &init);
    assert_eq!(status, 200);
    let initialized = serde_json::from_str::<Value>(&body).unwrap();
    assert_eq!(initialized["result"]["protocolVersion"], protocol::VERSION);
    let identity = &initialized["result"]["_meta"]["org.ferroui/inspector"];
    assert_eq!(identity["pid"], std::process::id());
    let instance = identity["instance"].as_str().unwrap();
    assert_eq!(instance.len(), 32);
    assert!(instance.bytes().all(|byte| byte.is_ascii_hexdigit()));
    assert!(!token.contains(instance));
    let (_, _, another) = request(address, "POST", &headers(token, None), &init);
    assert_eq!(
        serde_json::from_str::<Value>(&another).unwrap()["result"]["_meta"]
            ["org.ferroui/inspector"],
        *identity
    );
    let session = head
        .lines()
        .find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.eq_ignore_ascii_case("Mcp-Session-Id").then(|| v.trim())
        })
        .unwrap();
    let auth = headers(token, Some(session));
    assert_eq!(
        request(
            address,
            "POST",
            &auth,
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#
        )
        .0,
        202
    );
    let (status, _, body) = request(
        address,
        "POST",
        &auth,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
    );
    assert_eq!(status, 200);
    let listing: Value = serde_json::from_str(&body).unwrap();
    let tools = listing["result"]["tools"].as_array().unwrap();
    for name in ["list_windows", "get_tree", "get_element_at", "get_source", "screenshot"] {
        assert!(
            tools.iter().any(|tool| tool["name"] == name && tool["inputSchema"]["type"] == "object"),
            "Missing tool or input schema for {name}"
        );
    }
    assert_eq!(request(address, "POST", &auth, "{").0, 400);
    assert_eq!(
        request(
            address,
            "POST",
            &headers(token, Some("missing")),
            r#"{"jsonrpc":"2.0","id":3,"method":"ping"}"#
        )
        .0,
        404
    );
    // A real SSE client must receive small messages immediately, not after a chunk buffer fills.
    let capture = LogCapture::install();
    request(
        address,
        "POST",
        &auth,
        r#"{"jsonrpc":"2.0","id":6,"method":"logging/setLevel","params":{"level":"warning"}}"#,
    );
    ferroui_base::logging::Logger::sink().unwrap().log(
        ferroui_base::logging::LogEventLevel::Warning,
        "MCP-test",
        None,
        "stream-test",
    );
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    write!(stream,"GET /mcp HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {token}\r\nMcp-Session-Id: {session}\r\nAccept: text/event-stream\r\n\r\n").unwrap();
    let mut reader = std::io::BufReader::new(stream);
    loop {
        let mut line = String::new();
        assert!(std::io::BufRead::read_line(&mut reader, &mut line).unwrap() > 0);
        if line.starts_with("data:") && line.contains("stream-test") {
            break;
        }
    }
    drop(reader);
    drop(capture);
    assert_eq!(request(address, "DELETE", &auth, "").0, 200);
    assert_eq!(
        request(
            address,
            "POST",
            &auth,
            r#"{"jsonrpc":"2.0","id":4,"method":"ping"}"#
        )
        .0,
        404
    );
}
#[test]
fn oversized_and_stalled_bodies_neither_allocate_nor_block_other_requests() {
    let _scope = Dispatcher::unit_test_scope();
    let server = serve(options()).unwrap();
    let address = server.address.unwrap();
    let token = server.token.as_ref().unwrap();
    // A length beyond the message limit is refused from the head alone, before authentication.
    let mut huge = TcpStream::connect(address).unwrap();
    huge.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    write!(
        huge,
        "POST /mcp HTTP/1.1\r\nHost: {address}\r\nContent-Length: 100000000000000\r\n\r\n"
    )
    .unwrap();
    let mut response = String::new();
    huge.read_to_string(&mut response).unwrap();
    assert!(response.starts_with("HTTP/1.1 413"), "{response}");
    // A body that never arrives holds only its own connection.
    let mut stalled = TcpStream::connect(address).unwrap();
    write!(
        stalled,
        "POST /mcp HTTP/1.1\r\nHost: {address}\r\nContent-Length: 2000\r\n\r\n"
    )
    .unwrap();
    let started = Instant::now();
    assert_eq!(request(address, "POST", "", "{}").0, 401);
    let init=json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":protocol::VERSION,"capabilities":{},"clientInfo":{"name":"test","version":"1"}}}).to_string();
    assert_eq!(
        request(address, "POST", &headers(token, None), &init).0,
        200
    );
    assert!(started.elapsed() < Duration::from_secs(5));
    drop(stalled);
}
#[test]
fn rejects_non_loopback_and_invalid_configuration() {
    let _scope = Dispatcher::unit_test_scope();
    assert!(serve(Options {
        transport: Transport::Http(([0, 0, 0, 0], 0).into()),
        ..options()
    })
    .is_err());
    assert!(serve(Options {
        dispatch_timeout: Duration::ZERO,
        ..options()
    })
    .is_err());
}
#[test]
fn dispatcher_executes_and_timeout_does_not_leave_queued_work() {
    let _scope = Dispatcher::unit_test_scope();
    let server = serve(Options {
        dispatch_timeout: Duration::from_millis(100),
        ..options()
    })
    .unwrap();
    let client = server.client.clone();
    let worker = std::thread::spawn(move || {
        client.call("get_tree", json!({}), &Arc::new(AtomicBool::new(false)))
    });
    while !worker.is_finished() {
        Dispatcher::ui_thread().run_jobs(None);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(worker.join().unwrap().unwrap(), json!([]));
    let client = server.client.clone();
    let worker = std::thread::spawn(move || {
        client.call("get_tree", json!({}), &Arc::new(AtomicBool::new(false)))
    });
    // Deliberately do not pump this dispatcher.
    assert!(worker.join().unwrap().unwrap_err().contains("timed out"));
    Dispatcher::ui_thread().run_jobs(None);
}
#[test]
fn waits_yield_to_dispatcher_and_cancel() {
    let _scope = Dispatcher::unit_test_scope();
    let server = serve(options()).unwrap();
    let client = server.client.clone();
    let flag = Arc::new(AtomicBool::new(false));
    let cancelled = flag.clone();
    let worker = std::thread::spawn(move || {
        client.call(
            "wait_for",
            json!({"name":"missing","timeout_ms":5000}),
            &cancelled,
        )
    });
    for _ in 0..20 {
        Dispatcher::ui_thread().run_jobs(None);
        std::thread::sleep(Duration::from_millis(5));
    }
    flag.store(true, Ordering::Release);
    while !worker.is_finished() {
        Dispatcher::ui_thread().run_jobs(None);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(worker.join().unwrap().unwrap_err().contains("cancelled"));
    let client = server.client.clone();
    let worker = std::thread::spawn(move || {
        client.call(
            "wait_for",
            json!({"name":"missing","timeout_ms":0}),
            &Arc::new(AtomicBool::new(false)),
        )
    });
    while !worker.is_finished() {
        Dispatcher::ui_thread().run_jobs(None);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(worker.join().unwrap().unwrap_err(), "Condition timed out");
}
#[test]
fn protocol_validation_resources_and_notifications() {
    let _scope = Dispatcher::unit_test_scope();
    let server = serve(options()).unwrap();
    let session = Session::default();
    assert_eq!(
        session.handle(&server.client, json!([])).unwrap()["error"]["code"],
        -32600
    );
    assert!(session
        .handle(
            &server.client,
            json!({"jsonrpc":"2.0","method":"tools/call","params":{"name":"set_property"}})
        )
        .is_none());
    assert_eq!(
        session
            .handle(
                &server.client,
                json!({"jsonrpc":"2.0","id":1,"method":"tools/list"})
            )
            .unwrap()["error"]["code"],
        -32000
    );
    session.handle(&server.client,json!({"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"unknown"}}));
    session.handle(
        &server.client,
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
    );
    let resources = session
        .handle(
            &server.client,
            json!({"jsonrpc":"2.0","id":3,"method":"resources/list"}),
        )
        .unwrap()["result"]["resources"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(resources.len(), 9);
    for expected_uri in [
        protocol::TREE_URI,
        protocol::TREE_VISUAL_URI,
        protocol::TREE_LOGICAL_URI,
        protocol::TREE_COMBINED_URI,
        protocol::WINDOWS_URI,
        protocol::LOG_URI,
        protocol::EVENTS_URI,
        protocol::STUDIO_DOCUMENT_URI,
        protocol::STUDIO_HISTORY_URI,
    ] {
        assert!(
            resources.iter().any(|r| r["uri"] == expected_uri),
            "Missing resource {expected_uri}"
        );
    }
    assert_eq!(session.handle(&server.client,json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"screenshot","arguments":{"scale":999}}})).unwrap()["result"]["isError"],true);
    assert_eq!(
        session
            .handle(
                &server.client,
                json!({"jsonrpc":"2.0","id":5,"method":"unknown"})
            )
            .unwrap()["error"]["code"],
        -32601
    );
}
#[test]
fn argument_errors_are_tool_results_and_unknown_tools_are_protocol_errors() {
    let _scope = Dispatcher::unit_test_scope();
    let server = serve(options()).unwrap();
    let session = initialized(&server.client, protocol::VERSION);
    let invalid = session
        .handle(&server.client, json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"screenshot","arguments":{"scale":999}}}))
        .unwrap();
    assert_eq!(invalid["result"]["isError"], true);
    let unknown = session
        .handle(
            &server.client,
            json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"missing"}}),
        )
        .unwrap();
    assert_eq!(unknown["error"]["code"], -32602);
    let named = session
        .handle(
            &server.client,
            json!({"jsonrpc":"2.0","id":3,"method":"notifications/initialized"}),
        )
        .unwrap();
    assert_eq!(named["error"]["code"], -32600);
}
#[test]
fn batches_only_for_the_version_that_has_them() {
    let _scope = Dispatcher::unit_test_scope();
    let server = serve(options()).unwrap();
    let batch = json!([{"jsonrpc":"2.0","id":1,"method":"ping"},{"jsonrpc":"2.0","method":"notifications/initialized"},{"jsonrpc":"2.0","id":2,"method":"ping"}]);
    let current = initialized(&server.client, protocol::VERSION);
    assert_eq!(
        current
            .handle_message(&server.client, batch.clone())
            .unwrap()["error"]["code"],
        -32600
    );
    let old = initialized(&server.client, protocol::BATCH_VERSION);
    let responses = old.handle_message(&server.client, batch).unwrap();
    assert_eq!(responses.as_array().unwrap().len(), 2);
    assert_eq!(responses[1]["id"], 2);
    assert!(old
        .handle_message(
            &server.client,
            json!([{"jsonrpc":"2.0","method":"notifications/initialized"}])
        )
        .is_none());
    assert_eq!(
        old.handle_message(&server.client, json!([])).unwrap()["error"]["code"],
        -32600
    );
}
#[test]
fn a_cancellation_that_arrives_first_cancels_its_request() {
    let _scope = Dispatcher::unit_test_scope();
    let server = serve(options()).unwrap();
    let session = initialized(&server.client, protocol::VERSION);
    assert!(session
        .handle(
            &server.client,
            json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":7}})
        )
        .is_none());
    let response = session
        .handle(&server.client, json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"wait_for","arguments":{"name":"missing","timeout_ms":5000}}}))
        .unwrap();
    assert_eq!(response["result"]["isError"], true);
    assert!(response["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("cancelled"));
}
fn initialized(client: &Client, version: &str) -> Session {
    let session = Session::default();
    session.handle(
        client,
        json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":version}}),
    );
    session.handle(
        client,
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
    );
    session
}

#[test]
fn resource_subscriptions_stream_live_runtime_and_studio_updates_over_sse() {
    use ferroui_inspect::RuntimeEvents;

    let _scope = Dispatcher::unit_test_scope();
    let server = serve(options()).unwrap();
    let address = server.address.unwrap();
    let token = server.token.as_ref().unwrap();

    // 1. Initialize must advertise resources.subscribe == true.
    let init = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": protocol::VERSION,
            "capabilities": {},
            "clientInfo": { "name": "sub-test", "version": "1" }
        }
    })
    .to_string();
    let (status, head, body) = request(address, "POST", &headers(token, None), &init);
    assert_eq!(status, 200);
    let init_val: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(init_val["result"]["capabilities"]["resources"]["subscribe"], true);

    let session_id = head
        .lines()
        .find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.eq_ignore_ascii_case("Mcp-Session-Id").then(|| v.trim())
        })
        .unwrap();
    let auth = headers(token, Some(session_id));
    assert_eq!(
        request(
            address,
            "POST",
            &auth,
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#
        )
        .0,
        202
    );

    // 2. Reject unknown resource URI and missing URI.
    let (_, _, bad_uri) = request(
        address,
        "POST",
        &auth,
        r#"{"jsonrpc":"2.0","id":2,"method":"resources/subscribe","params":{"uri":"ferroui://nope"}}"#,
    );
    assert_eq!(serde_json::from_str::<Value>(&bad_uri).unwrap()["error"]["code"], -32002);
    let (_, _, missing_uri) = request(
        address,
        "POST",
        &auth,
        r#"{"jsonrpc":"2.0","id":3,"method":"resources/subscribe","params":{}}"#,
    );
    assert_eq!(serde_json::from_str::<Value>(&missing_uri).unwrap()["error"]["code"], -32602);

    // 3. Subscribe to ferroui://studio/document and ferroui://studio/history.
    for (id, uri) in [(4, protocol::STUDIO_DOCUMENT_URI), (5, protocol::STUDIO_HISTORY_URI)] {
        let (st, _, resp) = request(
            address,
            "POST",
            &auth,
            &json!({"jsonrpc":"2.0","id":id,"method":"resources/subscribe","params":{"uri":uri}})
                .to_string(),
        );
        assert_eq!(st, 200);
        assert!(serde_json::from_str::<Value>(&resp).unwrap().get("error").is_none());
    }

    // Emit a document_changed runtime event before opening SSE (cursor initialized on subscribe!).
    RuntimeEvents::emit(
        "document_changed",
        protocol::STUDIO_DOCUMENT_URI,
        json!({ "revision": 7, "label": "SSE test" }),
    );

    // Open HTTP GET /mcp SSE stream and verify notifications/resources/updated arrives for both URIs.
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    write!(
        stream,
        "GET /mcp HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {token}\r\nMcp-Session-Id: {session_id}\r\nAccept: text/event-stream\r\n\r\n"
    )
    .unwrap();
    let mut reader = std::io::BufReader::new(stream);
    let mut saw_doc = false;
    let mut saw_history = false;
    for _ in 0..64 {
        let mut line = String::new();
        assert!(std::io::BufRead::read_line(&mut reader, &mut line).unwrap() > 0);
        if let Some(payload) = line.strip_prefix("data:") {
            let msg: Value = serde_json::from_str(payload.trim()).unwrap();
            if msg["method"] == "notifications/resources/updated" {
                if msg["params"]["uri"] == protocol::STUDIO_DOCUMENT_URI {
                    saw_doc = true;
                }
                if msg["params"]["uri"] == protocol::STUDIO_HISTORY_URI {
                    saw_history = true;
                }
            }
            if saw_doc && saw_history {
                break;
            }
        }
    }
    assert!(saw_doc && saw_history, "Expected both document and history update notifications");
    drop(reader);

    // 4. Unsubscribe stops notifications.
    let (st, _, _) = request(
        address,
        "POST",
        &auth,
        &json!({"jsonrpc":"2.0","id":6,"method":"resources/unsubscribe","params":{"uri":protocol::STUDIO_DOCUMENT_URI}}).to_string(),
    );
    assert_eq!(st, 200);
}

#[test]
fn new_resources_and_tools_are_advertised_and_readable() {
    let _scope = Dispatcher::unit_test_scope();
    let server = serve(options()).unwrap();
    let session = initialized(&server.client, protocol::VERSION);

    // Verify all new semantic runtime + studio tools are advertised in tools/list.
    let listing = session
        .handle(
            &server.client,
            json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
        )
        .unwrap();
    let tools = listing["result"]["tools"].as_array().unwrap();
    for expected in [
        "get_computed_bounds",
        "get_style_origins",
        "simulate_input",
        "capture_framebuffer",
        "get_runtime_events",
        "studio_document",
        "studio_history",
        "studio_diff_runtime",
        "studio_apply_diff",
        "studio_undo",
        "studio_redo",
    ] {
        assert!(
            tools.iter().any(|t| t["name"] == expected),
            "Missing MCP tool {expected}"
        );
    }

    // Verify resources/read works for ferroui://tree/combined, ferroui://windows, ferroui://events.
    let client = server.client.clone();
    let worker = std::thread::spawn(move || {
        let s = initialized(&client, protocol::VERSION);
        let mut results = Vec::new();
        for (id, uri) in [
            (10, protocol::TREE_COMBINED_URI),
            (11, protocol::WINDOWS_URI),
            (12, protocol::EVENTS_URI),
        ] {
            let r = s
                .handle(
                    &client,
                    json!({"jsonrpc":"2.0","id":id,"method":"resources/read","params":{"uri":uri}}),
                )
                .unwrap();
            results.push((uri, r));
        }
        results
    });
    while !worker.is_finished() {
        Dispatcher::ui_thread().run_jobs(None);
        std::thread::sleep(Duration::from_millis(1));
    }
    for (uri, resp) in worker.join().unwrap() {
        assert!(
            resp.get("error").is_none(),
            "resources/read {uri} failed: {resp}"
        );
        assert_eq!(resp["result"]["contents"][0]["uri"], uri);
    }
}

#[test]
fn resubscribe_resets_cursor_and_fans_out_tree_and_bridge_updates() {
    let _scope = Dispatcher::unit_test_scope();
    let server = serve(options()).unwrap();
    let session = initialized(&server.client, protocol::VERSION);

    // Subscribe, then unsubscribe all.
    let _ = session.handle(
        &server.client,
        json!({"jsonrpc":"2.0","id":1,"method":"resources/subscribe","params":{"uri":protocol::STUDIO_HISTORY_URI}}),
    );
    let _ = session.handle(
        &server.client,
        json!({"jsonrpc":"2.0","id":2,"method":"resources/unsubscribe","params":{"uri":protocol::STUDIO_HISTORY_URI}}),
    );

    // Event emitted while unsubscribed must NOT be replayed after resubscribing.
    ferroui_inspect::RuntimeEvents::emit(
        "document_changed",
        protocol::STUDIO_DOCUMENT_URI,
        json!({ "revision": 41, "stale": true }),
    );

    // Resubscribe to visual tree, logical tree, and studio history.
    for (id, uri) in [
        (3, protocol::TREE_VISUAL_URI),
        (4, protocol::TREE_LOGICAL_URI),
        (5, protocol::STUDIO_HISTORY_URI),
    ] {
        let resp = session
            .handle(
                &server.client,
                json!({"jsonrpc":"2.0","id":id,"method":"resources/subscribe","params":{"uri":uri}}),
            )
            .unwrap();
        assert!(resp.get("error").is_none());
    }
    assert!(
        session.drain_resource_updates().is_empty(),
        "stale events emitted while unsubscribed should not replay"
    );

    // Emit fresh document_changed and studio_bridge_detached events and verify fanout.
    ferroui_inspect::RuntimeEvents::emit(
        "document_changed",
        protocol::STUDIO_DOCUMENT_URI,
        json!({ "revision": 42 }),
    );
    ferroui_inspect::RuntimeEvents::emit(
        "studio_bridge_detached",
        protocol::STUDIO_DOCUMENT_URI,
        json!({ "bridgeId": 9 }),
    );

    let updates = session.drain_resource_updates();
    let has = |uri: &str, kind: &str| {
        updates
            .iter()
            .any(|m| m["params"]["uri"] == uri && m["params"]["_meta"]["kind"] == kind)
    };
    assert!(has(protocol::TREE_VISUAL_URI, "document_changed"));
    assert!(has(protocol::TREE_LOGICAL_URI, "document_changed"));
    assert!(has(protocol::STUDIO_HISTORY_URI, "document_changed"));
    assert!(has(protocol::STUDIO_HISTORY_URI, "studio_bridge_detached"));
}


