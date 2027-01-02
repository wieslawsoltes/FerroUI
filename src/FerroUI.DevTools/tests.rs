use super::*;
use ferroui_base::input::InputManager;
use ferroui_base::{Ref, Size};
use ferroui_controls::testing::{TestServices, UnitTestApplication, UnitTestApplicationScope};
use ferroui_controls::{Button, Panel, TextBox, TopLevel, Window};
use serde_json::{json, Value};
use std::rc::Rc;
use std::sync::Mutex;
static TEST_LOCK: Mutex<()> = Mutex::new(());

fn fixture() -> (
    UnitTestApplicationScope,
    Ref<Window>,
    Ref<Panel>,
    Ref<Button>,
    Ref<TextBox>,
) {
    let mut services = TestServices::styled_window();
    let focus = TestServices::focusable_window();
    services.input_manager = Some(Rc::new(InputManager::new()));
    services.keyboard_device = focus.keyboard_device;
    services.keyboard_navigation = focus.keyboard_navigation;
    let app = UnitTestApplication::start(services);
    let window = Window::new();
    window.set_width(400.0);
    window.set_height(300.0);
    let panel = Panel::new();
    panel.set_name(Some("container".into()));
    let button = Button::new();
    button.set_name(Some("clickMe".into()));
    button.classes().add("action");
    button.set_width(120.0);
    button.set_height(40.0);
    let text = TextBox::new();
    text.set_name(Some("editor".into()));
    text.set_text(Some("initial"));
    panel.children().add(button.clone());
    panel.children().add(text.clone());
    window.set_content(Some(Rc::new(panel.clone())));
    window.show();
    window.measure(Size::new(400.0, 300.0));
    window.arrange(ferroui_base::Rect::new(0.0, 0.0, 400.0, 300.0));
    (app, window, panel, button, text)
}
fn command(session: &mut CdpSession, method: &str, params: Value) -> Value {
    let messages = session.handle(&json!({"id":1,"method":method,"params":params}).to_string());
    assert!(
        messages[0].get("error").is_none(),
        "{method}: {}",
        messages[0]
    );
    messages[0]["result"].clone()
}
fn find(session: &mut CdpSession, selector: &str) -> u64 {
    command(
        session,
        "DOM.querySelector",
        json!({"nodeId":1,"selector":selector}),
    )["nodeId"]
        .as_u64()
        .filter(|id| *id > 0)
        .unwrap()
}

#[test]
fn trees_selectors_and_stale_ids() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (_app, window, panel, button, _) = fixture();
    let mut session = CdpSession::new(&window.upcast::<TopLevel>(), "1");
    let doc = command(&mut session, "DOM.getDocument", json!({"depth":-1}));
    assert_eq!(doc["root"]["nodeType"], 9);
    let id = find(&mut session, "#clickMe");
    assert_eq!(find(&mut session, "Button.action"), id);
    assert_eq!(find(&mut session, "Panel > Button"), id);
    command(&mut session, "DOM.getDocument", json!({"tree":"logical"}));
    assert_eq!(find(&mut session, "#clickMe"), id);
    panel.children().remove(&button);
    let messages = session
        .handle(&json!({"id":2,"method":"DOM.getAttributes","params":{"nodeId":id}}).to_string());
    assert_eq!(messages[0]["error"]["code"], -32000);
    // The ID belongs to the control in the shared inspector: attached again, it is the same.
    panel.children().add(button);
    assert_eq!(find(&mut session, "#clickMe"), id);
}

#[test]
fn edits_styles_and_box_model_are_live() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (_app, window, _, button, _) = fixture();
    let mut session = CdpSession::new(&window.upcast::<TopLevel>(), "1");
    let id = find(&mut session, "#clickMe");
    command(
        &mut session,
        "DOM.setAttributeValue",
        json!({"nodeId":id,"name":"Width","value":"150"}),
    );
    assert_eq!(button.width(), 150.0);
    let computed = command(
        &mut session,
        "CSS.getComputedStyleForNode",
        json!({"nodeId":id}),
    );
    assert!(computed["computedStyle"]
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["name"] == "Width" && p["value"] == "150"));
    let styles = command(
        &mut session,
        "CSS.getMatchedStylesForNode",
        json!({"nodeId":id}),
    );
    assert!(styles["matchedCSSRules"].is_array());
    let model = command(&mut session, "DOM.getBoxModel", json!({"nodeId":id}));
    assert_eq!(model["model"]["border"].as_array().unwrap().len(), 8);
    let messages=session.handle(&json!({"id":2,"method":"DOM.setAttributeValue","params":{"nodeId":id,"name":"Width","value":"invalid"}}).to_string());
    assert!(messages[0].get("error").is_some());
    assert_eq!(button.width(), 150.0);
}

#[test]
fn text_input_and_accessibility_use_framework_services() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (_app, window, _, _, text) = fixture();
    let mut session = CdpSession::new(&window.upcast::<TopLevel>(), "1");
    let id = find(&mut session, "#editor");
    command(&mut session, "DOM.focus", json!({"nodeId":id}));
    text.set_selection_start(0);
    text.set_selection_end(7);
    command(&mut session, "Input.insertText", json!({"text":"CDP text"}));
    assert_eq!(text.text().as_deref(), Some("CDP text"));
    let attrs = command(&mut session, "DOM.getAttributes", json!({"nodeId":id}));
    assert!(attrs["attributes"]
        .as_array()
        .unwrap()
        .windows(2)
        .any(|p| p[0] == "Text" && p[1] == "CDP text"));
    let ax = command(&mut session, "Accessibility.getFullAXTree", json!({}));
    assert!(!ax["nodes"].as_array().unwrap().is_empty());
    let events = session.handle(
        &json!({"id":3,"method":"Runtime.evaluate","params":{"expression":"1+1"}}).to_string(),
    );
    assert_eq!(events[0]["error"]["code"], -32000);
}

#[test]
fn document_invalidation_and_protocol_errors() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (_app, window, panel, button, _) = fixture();
    let mut session = CdpSession::new(&window.upcast::<TopLevel>(), "1");
    command(&mut session, "DOM.enable", json!({}));
    command(&mut session, "DOM.getDocument", json!({}));
    assert!(session.poll().is_empty());
    button.classes().add("changed");
    let events = session.poll();
    assert!(events
        .iter()
        .any(|e| e["method"] == "DOM.attributeModified" && e["params"]["name"] == "class"));
    assert!(!events.iter().any(|e| e["method"] == "DOM.documentUpdated"));
    panel.children().add(Button::new());
    assert!(session
        .poll()
        .iter()
        .any(|e| e["method"] == "DOM.documentUpdated"));
    assert_eq!(session.handle("{")[0]["error"]["code"], -32700);
    assert_eq!(session.handle("{}")[0]["error"]["code"], -32600);
    assert_eq!(
        session.handle(r#"{"id":1,"method":"Missing.method"}"#)[0]["error"]["code"],
        -32601
    );
    assert_eq!(
        session.handle(r#"{"id":2,"method":"DOM.getDocument","params":{"depth":-2}}"#)[0]["error"]
            ["code"],
        -32602
    );
}

#[test]
fn targets_flattened_sessions_and_closed_windows() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (_app, window, _, _, _) = fixture();
    let mut browser = Browser::new();
    let target = browser.register(&window.clone().upcast());
    let connection = browser.connect(None).unwrap();
    let messages=browser.handle(connection,&json!({"id":1,"method":"Target.attachToTarget","params":{"targetId":target,"flatten":true}}).to_string());
    let session = messages[0]["result"]["sessionId"].as_str().unwrap();
    assert_eq!(messages[1]["method"], "Target.attachedToTarget");
    let messages = browser.handle(
        connection,
        &json!({"id":2,"sessionId":session,"method":"DOM.getDocument"}).to_string(),
    );
    assert_eq!(messages[0]["sessionId"], session);
    assert_eq!(messages[0]["result"]["root"]["nodeId"], 1);
    window.close();
    let messages = browser.poll(connection);
    assert!(messages
        .iter()
        .any(|e| e["method"] == "Target.detachedFromTarget"));
    assert_eq!(browser.discovery(9222), json!([]));
    browser.disconnect(connection);
}

#[test]
fn log_capture_forwards_and_restores_previous_sink() {
    use ferroui_base::logging::{LogEventLevel, Logger};
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (_app, window, _, _, _) = fixture();
    let previous = Logger::sink();
    {
        let mut browser = Browser::new();
        let target = browser.register(&window.upcast());
        let connection = browser.connect(Some(&target)).unwrap();
        browser.handle(connection, r#"{"id":1,"method":"Log.enable"}"#);
        Logger::try_get(LogEventLevel::Warning, "CDP-test")
            .unwrap()
            .log(None, "hello");
        assert!(browser
            .poll(connection)
            .iter()
            .any(|e| e["method"] == "Log.entryAdded"
                && e["params"]["entry"]["text"] == "[CDP-test] hello"));
    }
    assert_eq!(Logger::sink().is_some(), previous.is_some());
}

#[test]
fn browser_sessions_route_attachment_events_to_the_requesting_client() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (_app, window, _, _, _) = fixture();
    let mut browser = Browser::new();
    let target = browser.register(&window.upcast());
    let connection = browser.connect(None).unwrap();
    let result = browser.handle(
        connection,
        r#"{"id":1,"method":"Target.attachToBrowserTarget"}"#,
    );
    let parent = result[0]["result"]["sessionId"].as_str().unwrap();
    let result = browser.handle(connection, &json!({"id":2,"sessionId":parent,"method":"Target.attachToTarget","params":{"targetId":target,"flatten":true}}).to_string());
    assert_eq!(result[0]["sessionId"], parent);
    assert_eq!(result[1]["sessionId"], parent);
    let child = result[0]["result"]["sessionId"].as_str().unwrap();
    let result = browser.handle(
        connection,
        &json!({"id":3,"sessionId":child,"method":"DOM.getDocument"}).to_string(),
    );
    assert_eq!(result[0]["result"]["root"]["nodeType"], 9);
    let result = browser.handle(
        connection,
        r#"{"id":4,"method":"Target.setAutoAttach","params":{"autoAttach":true,"flatten":false}}"#,
    );
    assert_eq!(result[0]["error"]["code"], -32602);
    assert!(browser.poll(connection).is_empty());
}

#[test]
fn multiple_endpoints_share_the_log_tee_and_restore_it_after_the_last_drop() {
    use ferroui_base::logging::Logger;
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let previous = Logger::sink();
    let first = Browser::new();
    let sink = Logger::sink().unwrap();
    let second = Browser::new();
    assert!(std::sync::Arc::ptr_eq(&sink, &Logger::sink().unwrap()));
    drop(first);
    assert!(std::sync::Arc::ptr_eq(&sink, &Logger::sink().unwrap()));
    drop(second);
    assert_eq!(Logger::sink().is_some(), previous.is_some());
    if let Some(previous) = previous {
        assert!(std::sync::Arc::ptr_eq(&previous, &Logger::sink().unwrap()));
    }
}

#[test]
fn immutable_names_and_invalid_input_do_not_mutate_controls() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (_app, window, _, button, _) = fixture();
    let mut session = CdpSession::new(&window.clone().upcast::<TopLevel>(), "1");
    let id = find(&mut session, "#clickMe");
    let result = session.handle(&json!({"id":1,"method":"DOM.setAttributeValue","params":{"nodeId":id,"name":"Name","value":"changed"}}).to_string());
    assert!(result[0].get("error").is_some());
    assert_eq!(button.name().as_deref(), Some("clickMe"));
    let result = session.handle(r#"{"id":2,"method":"Input.dispatchMouseEvent","params":{"type":"mousePressed","button":"left","y":0}}"#);
    assert_eq!(result[0]["error"]["code"], -32602);
    let result = session.handle(r#"{"id":3,"method":"Input.dispatchTouchEvent","params":{"type":"touchStart","touchPoints":[]}}"#);
    assert_eq!(result[0]["error"]["code"], -32602);
    window.close();
    let result = session.handle(r#"{"id":4,"method":"DOM.getDocument"}"#);
    assert_eq!(result[0]["error"]["code"], -32000);
}

#[test]
fn children_arrive_before_the_response_and_unsafe_style_queries_are_rejected() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (_app, window, _, _, _) = fixture();
    let mut session = CdpSession::new(&window.upcast::<TopLevel>(), "1");
    let panel = find(&mut session, "#container");
    let pushed = session.handle(&json!({"id":5,"method":"DOM.pushNodesByBackendIdsToFrontend","params":{"backendNodeIds":[panel,999999]}}).to_string());
    assert_eq!(pushed[0]["method"], "DOM.setChildNodes");
    assert_eq!(
        pushed.last().unwrap()["result"]["nodeIds"],
        json!([panel, 0])
    );
    let restored = session
        .handle(r#"{"id":6,"method":"DOM.pushNodeByPathToFrontend","params":{"path":"0,Window"}}"#);
    assert_eq!(restored.last().unwrap()["result"]["nodeId"], 2);
    let messages = session.handle(
        &json!({"id":1,"method":"DOM.requestChildNodes","params":{"nodeId":panel}}).to_string(),
    );
    assert_eq!(messages[0]["method"], "DOM.setChildNodes");
    assert_eq!(messages[0]["params"]["nodes"].as_array().unwrap().len(), 2);
    assert_eq!(messages.last().unwrap()["id"], 1);
    for selector in ["^", ":not(^)", "> Button", "Button >", "Button, > TextBox"] {
        let result = session.handle(&json!({"id":2,"method":"DOM.querySelectorAll","params":{"nodeId":1,"selector":selector}}).to_string());
        assert!(result[0].get("error").is_some(), "{selector}: {result:?}");
    }
}

#[test]
fn performance_metrics_are_the_labelled_memory_counters() {
    // #1909.
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (_app, window, _, _, _) = fixture();
    let mut session = CdpSession::new(&window.upcast::<TopLevel>(), "1");
    command(&mut session, "Performance.enable", json!({}));
    let metrics = command(&mut session, "Performance.getMetrics", json!({}));
    let names: Vec<&str> = metrics["metrics"].as_array().unwrap().iter().filter_map(|m| m["name"].as_str()).collect();
    assert!(names.contains(&"Bitmaps.Live bitmaps"), "{names:?}");
    assert!(names.contains(&"Bitmaps.Decoded bytes"), "{names:?}");
    assert!(names.contains(&"Visual tree.Visuals"), "{names:?}");
    let visuals = metrics["metrics"].as_array().unwrap().iter().find(|m| m["name"] == "Visual tree.Visuals").unwrap();
    assert!(visuals["value"].as_u64().unwrap() >= 3);
    command(&mut session, "Performance.disable", json!({}));
}

#[test]
fn semantic_snapshot_css_attribute_selectors_and_dom_extensions() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (_app, window, _, button, text) = fixture();
    window.set_title(Some("DevTools Showcase".into()));
    let mut session = CdpSession::new(&window.upcast::<TopLevel>(), "1");

    // FerroUI.getSnapshot returns semantic nodes with ARIA roles, bounds, and test IDs.
    let snap = command(&mut session, "FerroUI.getSnapshot", json!({}));
    assert_eq!(snap["revision"], 1);
    assert_eq!(snap["title"], "DevTools Showcase");
    let nodes = snap["nodes"].as_array().unwrap();
    let btn_node = nodes
        .iter()
        .find(|n| n["testId"] == "clickMe")
        .expect("button semantic node");
    assert_eq!(btn_node["controlType"], "Button");
    assert_eq!(btn_node["role"], "button");
    assert_eq!(btn_node["enabled"], true);
    let btn_id = btn_node["nodeId"].as_u64().unwrap();

    // Monotonic revision increments on subsequent snapshots.
    let snap2 = command(&mut session, "FerroUI.getSnapshot", json!({}));
    assert_eq!(snap2["revision"], 2);

    // CSS attribute selectors query by data-testid, role, and data-ferroui-type.
    assert_eq!(find(&mut session, r#"[data-testid="clickMe"]"#), btn_id);
    assert_eq!(find(&mut session, r#"Button[role="button"]"#), btn_id);
    let editor_id = find(&mut session, r#"[data-ferroui-type="TextBox"]"#);
    assert!(editor_id > 0);

    // DOM.resolveNode <-> DOM.requestNode roundtrip.
    let resolved = command(&mut session, "DOM.resolveNode", json!({"nodeId": btn_id}));
    let obj_id = resolved["object"]["objectId"].as_str().unwrap();
    assert_eq!(obj_id, format!("ferroui-node:{btn_id}"));
    let req = command(&mut session, "DOM.requestNode", json!({"objectId": obj_id}));
    assert_eq!(req["nodeId"], btn_id);

    // DOM.getOuterHTML & DOM.getFlattenedDocument.
    let html = command(&mut session, "DOM.getOuterHTML", json!({"nodeId": btn_id}));
    let markup = html["outerHTML"].as_str().unwrap();
    assert!(markup.contains("<Button"), "outerHTML: {markup}");
    assert!(markup.contains(r#"data-testid="clickMe""#), "outerHTML: {markup}");
    let flat = command(&mut session, "DOM.getFlattenedDocument", json!({"depth": -1}));
    assert!(flat["nodes"].as_array().unwrap().len() >= 4);

    // DOM.performSearch / getSearchResults / discardSearchResults.
    let search = command(&mut session, "DOM.performSearch", json!({"query": "clickMe"}));
    let search_id = search["searchId"].as_str().unwrap().to_owned();
    let count = search["resultCount"].as_u64().unwrap();
    assert!(count >= 1);
    let results = command(
        &mut session,
        "DOM.getSearchResults",
        json!({"searchId": search_id, "fromIndex": 0, "toIndex": count}),
    );
    assert!(results["nodeIds"]
        .as_array()
        .unwrap()
        .contains(&json!(btn_id)));
    command(
        &mut session,
        "DOM.discardSearchResults",
        json!({"searchId": search_id}),
    );

    // DOM.scrollIntoViewIfNeeded and FerroUI.invokePattern (set_value).
    command(
        &mut session,
        "DOM.scrollIntoViewIfNeeded",
        json!({"nodeId": btn_id}),
    );
    command(
        &mut session,
        "FerroUI.invokePattern",
        json!({"nodeId": editor_id, "pattern": "set_value", "value": "Updated via pattern"}),
    );
    assert_eq!(text.text().as_deref(), Some("Updated via pattern"));
    let _ = button;
}

#[test]
fn emulation_navigation_actions_accessibility_and_browser_bounds() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (_app, window, _, _, _) = fixture();
    let mut session = CdpSession::new(&window.clone().upcast::<TopLevel>(), "1");

    // Emulation.setDeviceMetricsOverride resizes the window.
    command(
        &mut session,
        "Emulation.setDeviceMetricsOverride",
        json!({"width": 640, "height": 480, "deviceScaleFactor": 1, "mobile": false}),
    );
    assert_eq!(window.width(), 640.0);
    assert_eq!(window.height(), 480.0);

    // Emulation.setEmulatedMedia switches color scheme cleanly.
    command(
        &mut session,
        "Emulation.setEmulatedMedia",
        json!({"features": [{"name": "prefers-color-scheme", "value": "dark"}]}),
    );
    command(
        &mut session,
        "Emulation.setEmulatedMedia",
        json!({"features": [{"name": "prefers-color-scheme", "value": ""}]}),
    );

    // Custom FerroUI actions via FerroUI.invokeAction / listActions.
    register_action("test.echo", |args| Ok(json!({"echo": args})));
    let actions = command(&mut session, "FerroUI.listActions", json!({}));
    assert!(actions["actions"]
        .as_array()
        .unwrap()
        .contains(&json!("test.echo")));
    let echoed = command(
        &mut session,
        "FerroUI.invokeAction",
        json!({"name": "test.echo", "args": {"k": 42}}),
    );
    assert_eq!(echoed["result"]["echo"]["k"], 42);
    unregister_action("test.echo");

    // Page.navigate accepts ferroui://, records history, and rejects external URLs.
    command(&mut session, "Page.enable", json!({}));
    let nav = command(
        &mut session,
        "Page.navigate",
        json!({"url": "ferroui://page/settings"}),
    );
    assert_eq!(nav["frameId"], "1");
    let history = command(&mut session, "Page.getNavigationHistory", json!({}));
    assert_eq!(history["currentIndex"], 1);
    assert_eq!(history["entries"][1]["url"], "ferroui://page/settings");
    let initial_entry_id = history["entries"][0]["id"].as_u64().unwrap();
    command(
        &mut session,
        "Page.navigateToHistoryEntry",
        json!({"entryId": initial_entry_id}),
    );
    let history_back = command(&mut session, "Page.getNavigationHistory", json!({}));
    assert_eq!(history_back["currentIndex"], 0);
    let bad_nav = session.handle(
        r#"{"id":9,"method":"Page.navigate","params":{"url":"https://example.org"}}"#,
    );
    assert_eq!(bad_nav[0]["error"]["code"], -32602);

    // Page.reload invokes optional ferroui.reload action and emits lifecycle events.
    let reloaded = std::rc::Rc::new(std::cell::Cell::new(false));
    let reloaded_flag = reloaded.clone();
    register_action("ferroui.reload", move |_| {
        reloaded_flag.set(true);
        Ok(json!({"reloaded": true}))
    });
    let reload_msgs = session.handle(r#"{"id":10,"method":"Page.reload","params":{}}"#);
    assert!(reload_msgs[0].get("error").is_none());
    assert!(reloaded.get());
    assert!(reload_msgs
        .iter()
        .any(|m| m["method"] == "Page.frameNavigated"));
    assert!(reload_msgs
        .iter()
        .any(|m| m["method"] == "Page.loadEventFired"
            && m["params"]["timestamp"].as_f64().unwrap_or(0.0) > 1_000_000_000.0));
    unregister_action("ferroui.reload");

    // Emulation.clearDeviceMetricsOverride restores original viewport dimensions.
    command(&mut session, "Emulation.clearDeviceMetricsOverride", json!({}));
    assert_eq!(window.width(), 400.0);
    assert_eq!(window.height(), 300.0);

    // Accessibility.getRootAXNode and WAI-ARIA role matching in queryAXTree.
    let root_ax = command(&mut session, "Accessibility.getRootAXNode", json!({}));
    assert!(root_ax["node"]["nodeId"].is_string());
    let buttons_ax = command(
        &mut session,
        "Accessibility.queryAXTree",
        json!({"role": "button"}),
    );
    assert!(!buttons_ax["nodes"].as_array().unwrap().is_empty());

    // FerroUI.getFrameStats and FerroUI.visualAudit.
    let stats = command(&mut session, "FerroUI.getFrameStats", json!({}));
    assert!(stats["nodeId"].is_u64());
    assert!(stats["renderUpdates"].is_u64());
    let audit = command(&mut session, "FerroUI.visualAudit", json!({}));
    assert!(audit["findings"].is_array());

    // Browser window bounds & Target.activateTarget.
    let mut browser = Browser::new();
    let target = browser.register(&window.clone().upcast());
    let conn = browser.connect(None).unwrap();
    let win_info = browser.handle(
        conn,
        &json!({"id":1,"method":"Browser.getWindowForTarget","params":{"targetId":target}}).to_string(),
    );
    let win_id = win_info[0]["result"]["windowId"].as_u64().unwrap();
    let set_bounds = browser.handle(
        conn,
        &json!({"id":2,"method":"Browser.setWindowBounds","params":{"windowId":win_id,"bounds":{"width":720,"height":540}}}).to_string(),
    );
    assert!(set_bounds[0].get("error").is_none());
    assert_eq!(window.width(), 720.0);
    assert_eq!(window.height(), 540.0);
    let act = browser.handle(
        conn,
        &json!({"id":3,"method":"Target.activateTarget","params":{"targetId":target}}).to_string(),
    );
    assert!(act[0].get("error").is_none());
    browser.disconnect(conn);
}

#[test]
fn round2_edge_cases_selectors_password_redaction_depth_zero_and_touch_emulation() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (_app, window, _panel, _button, text) = fixture();
    text.set_password_char('*');
    text.set_text(Some("top-secret"));
    let mut session = CdpSession::new(&window.clone().upcast::<TopLevel>(), "1");

    // Password value must be redacted in semantic snapshot and AX tree.
    let snap = command(&mut session, "FerroUI.getSnapshot", json!({}));
    let nodes = snap["nodes"].as_array().unwrap();
    let editor = nodes
        .iter()
        .find(|n| n["testId"] == "editor")
        .expect("editor semantic node");
    assert!(
        editor.get("value").is_none() || editor["value"].is_null(),
        "password text must not leak in snapshot: {editor}"
    );
    let ax = command(&mut session, "Accessibility.getFullAXTree", json!({}));
    for n in ax["nodes"].as_array().unwrap() {
        assert_ne!(n["value"]["value"], "top-secret");
    }

    // Read-only TextBox rejects set_value pattern.
    let editor_id = editor["nodeId"].as_u64().unwrap();
    text.set_is_read_only(true);
    let ro_resp = session.handle(
        &json!({"id":2,"method":"FerroUI.invokePattern","params":{"nodeId":editor_id,"pattern":"set_value","value":"hacked"}}).to_string(),
    );
    assert!(ro_resp[0].get("error").is_some());
    assert_eq!(text.text().as_deref(), Some("top-secret"));

    // Multi-byte UTF-8 backslash selector must not panic and case-insensitive attr selector works.
    let _ = session.handle(
        &json!({"id":3,"method":"DOM.querySelectorAll","params":{"nodeId":1,"selector":"[data-testid=\"\\é\"]"}}).to_string(),
    );
    let ci_id = find(&mut session, r#"[data-testid="CLICKME" i]"#);
    assert!(ci_id > 0);
    // Native FerroUI property selector fallback still works.
    let native_id = find(&mut session, "Button[IsEnabled=True]");
    assert_eq!(native_id, ci_id);

    // DOM.getDocument enforces the formally verified depth in {-1} ∪ [1, 256], while
    // DOM.describeNode accepts depth: 0 to describe a node without child expansion.
    let doc0_err = session.handle(r#"{"id":3,"method":"DOM.getDocument","params":{"depth":0}}"#);
    assert!(doc0_err[0].get("error").is_some());
    let desc0 = command(
        &mut session,
        "DOM.describeNode",
        json!({"nodeId": 1, "depth": 0}),
    );
    assert_eq!(desc0["node"]["nodeId"], 1);
    assert!(desc0["node"].get("children").is_none());

    // Null params accepted as empty object.
    let null_params = session.handle(r#"{"id":4,"method":"FerroUI.listActions","params":null}"#);
    assert!(null_params[0].get("error").is_none());

    // Input.emulateTouchFromMouseEvent is supported.
    command(
        &mut session,
        "Input.emulateTouchFromMouseEvent",
        json!({"type": "mousePressed", "x": 10, "y": 10, "button": "left"}),
    );
    command(
        &mut session,
        "Input.emulateTouchFromMouseEvent",
        json!({"type": "mouseReleased", "x": 10, "y": 10, "button": "left"}),
    );
}

#[test]
fn round3_core_cdp_hardening_tests() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (_app, window, panel, _button, text) = fixture();
    let label = ferroui_controls::TextBlock::new();
    label.set_name(Some("staticLabel".into()));
    label.set_text(Some("Static"));
    panel.children().add(label.clone());
    window.measure(Size::new(400.0, 300.0));
    window.arrange(ferroui_base::Rect::new(0.0, 0.0, 400.0, 300.0));

    let mut session = CdpSession::new(&window.clone().upcast::<TopLevel>(), "1");

    // 1. select_all works on enabled TextBox and selects full text.
    text.set_text(Some("Hello World"));
    let editor_id = find(&mut session, "#editor");
    command(
        &mut session,
        "FerroUI.invokePattern",
        json!({"nodeId": editor_id, "pattern": "select_all"}),
    );
    assert_eq!(text.selected_text(), "Hello World");

    // Disabled TextBox rejects set_value, and static TextBlock rejects set_value.
    text.set_is_enabled(false);
    let dis_err = session.handle(
        &json!({"id": 2, "method": "FerroUI.invokePattern", "params": {"nodeId": editor_id, "pattern": "set_value", "value": "nope"}}).to_string(),
    );
    assert!(dis_err[0].get("error").is_some());
    assert_eq!(text.text().as_deref(), Some("Hello World"));
    text.set_is_enabled(true);

    let label_id = find(&mut session, "#staticLabel");
    let lbl_err = session.handle(
        &json!({"id": 3, "method": "FerroUI.invokePattern", "params": {"nodeId": label_id, "pattern": "set_value", "value": "hack"}}).to_string(),
    );
    assert!(lbl_err[0].get("error").is_some());
    assert_eq!(label.text().as_deref(), Some("Static"));

    // 2. Password redaction in getProperties and getComputedStyleForNode.
    text.set_password_char('*');
    text.set_text(Some("hunter2"));
    let props = command(&mut session, "FerroUI.getProperties", json!({"nodeId": editor_id}));
    let props_str = props.to_string();
    assert!(!props_str.contains("hunter2"), "password leaked in getProperties: {props_str}");
    let css = command(
        &mut session,
        "CSS.getComputedStyleForNode",
        json!({"nodeId": editor_id}),
    );
    assert!(!css.to_string().contains("hunter2"));

    // 3. Emulation.setEmulatedMedia sets and resets prefers-color-scheme, rejects non-array.
    command(
        &mut session,
        "Emulation.setEmulatedMedia",
        json!({"features": [{"name": "prefers-color-scheme", "value": "dark"}]}),
    );
    assert!(window.requested_theme_variant().is_some());
    command(
        &mut session,
        "Emulation.setEmulatedMedia",
        json!({"features": []}),
    );
    assert!(window.requested_theme_variant().is_none());
    let bad_media = session.handle(
        &json!({"id": 4, "method": "Emulation.setEmulatedMedia", "params": {"features": "dark"}})
            .to_string(),
    );
    assert_eq!(bad_media[0]["error"]["code"], -32602);

    // 4. DOM.getFlattenedDocument includes parentId: 1 on root element.
    let flat = command(&mut session, "DOM.getFlattenedDocument", json!({"depth": 2}));
    let flat_nodes = flat["nodes"].as_array().unwrap();
    assert!(flat_nodes.len() >= 2);
    assert_eq!(flat_nodes[0]["nodeId"], 1);
    assert_eq!(flat_nodes[1]["parentId"], 1);

    // 5. Optional null params & validation on getOuterHTML and queryAXTree.
    let html = command(
        &mut session,
        "DOM.getOuterHTML",
        json!({"nodeId": null, "backendNodeId": null}),
    );
    assert!(html["outerHTML"].as_str().unwrap().contains("Window"));
    let ax_null = command(
        &mut session,
        "Accessibility.queryAXTree",
        json!({"nodeId": null, "role": "button"}),
    );
    assert!(!ax_null["nodes"].as_array().unwrap().is_empty());
    let ax_bad = session.handle(
        &json!({"id": 5, "method": "Accessibility.queryAXTree", "params": {"role": 123}})
            .to_string(),
    );
    assert_eq!(ax_bad[0]["error"]["code"], -32602);

    // 6. Empty CSS attr operators never match.
    for sel in [r#"[data-testid^=""]"#, r#"[data-testid$=""]"#, r#"[data-testid*=""]"#] {
        let res = command(
            &mut session,
            "DOM.querySelectorAll",
            json!({"nodeId": 1, "selector": sel}),
        );
        assert!(res["nodeIds"].as_array().unwrap().is_empty(), "{sel} matched");
    }

    // 7. Input edge cases: char with CR ignored, W3C special keys, touchCancel with points.
    command(
        &mut session,
        "Input.dispatchKeyEvent",
        json!({"type": "char", "text": "\r"}),
    );
    for key in ["Enter", "PrintScreen", "Numpad0", "NumpadEnter", "Unidentified"] {
        command(
            &mut session,
            "Input.dispatchKeyEvent",
            json!({"type": "keyDown", "key": key}),
        );
    }
    command(
        &mut session,
        "Input.dispatchTouchEvent",
        json!({"type": "touchStart", "touchPoints": [{"id": 1, "x": 20, "y": 20}]}),
    );
    command(
        &mut session,
        "Input.dispatchTouchEvent",
        json!({"type": "touchCancel", "touchPoints": [{"id": 1, "x": 20, "y": 20}]}),
    );
    command(
        &mut session,
        "Input.dispatchMouseEvent",
        json!({"type": "mousePressed", "x": 20, "y": 20, "button": "left", "clickCount": 1}),
    );
    command(
        &mut session,
        "Input.dispatchMouseEvent",
        json!({"type": "mouseMoved", "x": 25, "y": 20}),
    );
    command(
        &mut session,
        "Input.dispatchMouseEvent",
        json!({"type": "mouseReleased", "x": 25, "y": 20, "button": "left", "clickCount": 1}),
    );

    // 8. Browser session validation, attached flag, and detached target persistence across poll.
    let mut browser = Browser::new();
    let tid = browser.register(&window.clone().upcast::<TopLevel>());
    let conn = browser.connect(None).unwrap();
    let bad_sess = browser.handle(
        conn,
        &json!({"id": 10, "sessionId": "nonexistent", "method": "Browser.getVersion", "params": {}})
            .to_string(),
    );
    assert!(bad_sess[0].get("error").is_some());

    let auto = browser.handle(
        conn,
        &json!({"id": 11, "method": "Target.setAutoAttach", "params": {"autoAttach": true, "flatten": true}})
            .to_string(),
    );
    let attached_ev = auto
        .iter()
        .find(|m| m["method"] == "Target.attachedToTarget")
        .expect("auto attached");
    assert_eq!(attached_ev["params"]["targetInfo"]["attached"], true);
    let sid = attached_ev["params"]["sessionId"].as_str().unwrap().to_owned();

    // Empty sessionId is rejected.
    let empty_det = browser.handle(
        conn,
        &json!({"id": 12, "method": "Target.detachFromTarget", "params": {"sessionId": ""}})
            .to_string(),
    );
    assert_eq!(empty_det[0]["error"]["code"], -32602);

    // Detach by omitting params.sessionId when sent on the flattened session itself.
    let det = browser.handle(
        conn,
        &json!({"id": 13, "sessionId": sid, "method": "Target.detachFromTarget", "params": {}})
            .to_string(),
    );
    assert!(det[0].get("error").is_none());

    // Subsequent poll must NOT auto-reattach the explicitly detached target.
    let polled = browser.poll(conn);
    assert!(
        !polled.iter().any(|m| m["method"] == "Target.attachedToTarget"),
        "detached target was re-attached: {polled:?}"
    );
    let targets = browser.handle(
        conn,
        &json!({"id": 14, "method": "Target.getTargets", "params": {}}).to_string(),
    );
    let info = targets[0]["result"]["targetInfos"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["targetId"] == tid)
        .unwrap();
    assert_eq!(info["attached"], false);
    browser.disconnect(conn);
}

#[test]
fn password_selector_oracle_and_password_char_clear_are_blocked() {
    use ferroui_base::input::text_input::{TextInputContentType, TextInputOptions};

    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (_app, window, panel, _button, text) = fixture();
    text.set_password_char('*');
    text.set_text(Some("SuperSecret42"));

    // Also add a second TextBox marked as password purely via TextInputOptions.ContentType.
    let pin_box = TextBox::new();
    pin_box.set_name(Some("pinEditor".into()));
    TextInputOptions::set_content_type(&pin_box.clone().upcast(), TextInputContentType::Pin);
    pin_box.set_text(Some("9876"));
    panel.children().add(pin_box.clone());
    window.measure(Size::new(400.0, 300.0));
    window.arrange(ferroui_base::Rect::new(0.0, 0.0, 400.0, 300.0));

    let mut session = CdpSession::new(&window.clone().upcast::<TopLevel>(), "1");
    let editor_id = find(&mut session, "#editor");
    let pin_id = find(&mut session, "#pinEditor");

    // 1. Live Selector::match_ must NOT act as an oracle on password Text/Value properties.
    for selector in [
        "TextBox[Text=SuperSecret42]",
        "TextBox:not(TextBox[Text=WrongValue])",
        "TextBox[Text=9876]",
    ] {
        let res = command(
            &mut session,
            "DOM.querySelectorAll",
            json!({"nodeId": 1, "selector": selector}),
        );
        let ids = res["nodeIds"].as_array().unwrap();
        assert!(
            !ids.contains(&json!(editor_id)) && !ids.contains(&json!(pin_id)),
            "password oracle matched via selector '{selector}': {ids:?}"
        );
    }
    let attached_oracle = session.handle(
        &json!({"id": 9, "method": "DOM.querySelectorAll", "params": {"nodeId": 1, "selector": "TextBox[(TextBox.Text)=SuperSecret42]"}}).to_string(),
    );
    assert!(
        attached_oracle[0].get("error").is_some()
            || attached_oracle[0]["result"]["nodeIds"]
                .as_array()
                .is_some_and(|ids| !ids.contains(&json!(editor_id))),
        "attached-property password oracle leaked: {attached_oracle:?}"
    );

    // 2. DOM.performSearch must NOT return the password node when searching for plaintext.
    let search = command(
        &mut session,
        "DOM.performSearch",
        json!({"query": "SuperSecret42"}),
    );
    assert_eq!(search["resultCount"], 0);

    // 3. Clearing or weakening PasswordChar / ContentType / RevealPassword=true via DevTools is rejected.
    let clear_err = session.handle(
        &json!({"id": 10, "method": "FerroUI.setProperty", "params": {"nodeId": editor_id, "name": "PasswordChar", "clear": true}}).to_string(),
    );
    assert!(clear_err[0].get("error").is_some(), "clear PasswordChar succeeded: {clear_err:?}");
    assert_eq!(text.password_char(), '*');

    let set_zero_err = session.handle(
        &json!({"id": 11, "method": "DOM.setAttributeValue", "params": {"nodeId": editor_id, "name": "PasswordChar", "value": ""}}).to_string(),
    );
    assert!(set_zero_err[0].get("error").is_some());
    assert_eq!(text.password_char(), '*');

    let reveal_err = session.handle(
        &json!({"id": 12, "method": "FerroUI.setProperty", "params": {"nodeId": editor_id, "name": "RevealPassword", "value": true}}).to_string(),
    );
    assert!(reveal_err[0].get("error").is_some());

    // 4. ContentType=Pin TextBox is also marked isPassword and redacted in snapshot & properties.
    let snap = command(&mut session, "FerroUI.getSnapshot", json!({}));
    let pin_node = snap["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["testId"] == "pinEditor")
        .expect("pinEditor node");
    assert_eq!(pin_node["isPassword"], true);
    assert!(pin_node.get("value").is_none() || pin_node["value"].is_null());
    let pin_props = command(&mut session, "FerroUI.getProperties", json!({"nodeId": pin_id}));
    assert!(!pin_props.to_string().contains("9876"));
}

#[test]
fn browser_handle_reentrant_allows_nested_cdp_commands_during_action_and_pattern() {
    use std::cell::RefCell;

    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (_app, window, _panel, _button, _text) = fixture();
    let browser = Rc::new(RefCell::new(Browser::new()));
    let target = browser.borrow_mut().register(&window.clone().upcast());
    let conn = browser.borrow_mut().connect(Some(&target)).unwrap();

    // Register a custom action that simulates a modal dialog reentering Browser::handle_reentrant.
    let nested_browser = browser.clone();
    register_action("test.reenter", move |_| {
        let nested = Browser::handle_reentrant(
            &nested_browser,
            conn,
            r#"{"id":99,"method":"DOM.getDocument","params":{"depth":1}}"#,
        );
        assert!(
            nested[0].get("error").is_none(),
            "nested CDP call failed inside action: {nested:?}"
        );
        Ok(json!({"nestedRootNodeType": nested[0]["result"]["root"]["nodeType"]}))
    });

    let outer = Browser::handle_reentrant(
        &browser,
        conn,
        r#"{"id":1,"method":"FerroUI.invokeAction","params":{"name":"test.reenter"}}"#,
    );
    unregister_action("test.reenter");
    assert!(outer[0].get("error").is_none(), "outer call failed: {outer:?}");
    assert_eq!(outer[0]["result"]["result"]["nestedRootNodeType"], 9);

    // Also verify failing ferroui.navigate action propagates error instead of swallowing it.
    register_action("ferroui.navigate", |_| Err("route rejected".into()));
    let nav_err = Browser::handle_reentrant(
        &browser,
        conn,
        r#"{"id":2,"method":"Page.navigate","params":{"url":"ferroui://bad"}}"#,
    );
    unregister_action("ferroui.navigate");
    assert!(
        nav_err[0].get("error").is_some(),
        "failing ferroui.navigate error was swallowed: {nav_err:?}"
    );
    browser.borrow_mut().disconnect(conn);
}

#[test]
fn semantic_runtime_cdp_commands_events_and_studio_bridge() {
    use ferroui_inspect::{register_document_bridge, DocumentBridge, RuntimeEvents};
    use std::cell::RefCell;

    struct MockStudioBridge {
        revision: RefCell<u64>,
        source: RefCell<String>,
        history: RefCell<Vec<String>>,
    }
    impl DocumentBridge for MockStudioBridge {
        fn get_document(&self, _args: &Value) -> Result<Value, String> {
            Ok(json!({
                "uri": "ferres://Mock/Main.xaml",
                "revision": *self.revision.borrow(),
                "source": self.source.borrow().clone(),
                "bindings": { "mapped_count": 1 }
            }))
        }
        fn get_history(&self, _args: &Value) -> Result<Value, String> {
            let stack = self.history.borrow();
            Ok(json!({
                "revision": *self.revision.borrow(),
                "can_undo": !stack.is_empty(),
                "can_redo": false,
                "undo_count": stack.len(),
                "redo_count": 0
            }))
        }
        fn diff_runtime(&self, _args: &Value) -> Result<Value, String> {
            Ok(json!({
                "revision": *self.revision.borrow(),
                "has_changes": true,
                "diffs": [{ "property": "Width", "runtime_value": "200" }]
            }))
        }
        fn apply_diff(&self, args: &Value) -> Result<Value, String> {
            let dry_run = args["dry_run"].as_bool().unwrap_or(false);
            let label = args["label"].as_str().unwrap_or("Edit").to_owned();
            if dry_run {
                return Ok(json!({
                    "applied": false,
                    "dry_run": true,
                    "revision": *self.revision.borrow(),
                    "proposed_revision": *self.revision.borrow() + 1,
                    "label": label
                }));
            }
            if let Some(expected) = args["expected_revision"].as_u64() {
                if expected != *self.revision.borrow() {
                    return Err("Revision conflict".into());
                }
            }
            *self.revision.borrow_mut() += 1;
            self.history.borrow_mut().push(label.clone());
            *self.source.borrow_mut() = "<Canvas Width=\"200\" />".into();
            RuntimeEvents::emit(
                "document_changed",
                "ferroui://studio/document",
                json!({ "revision": *self.revision.borrow(), "label": label }),
            );
            Ok(json!({
                "applied": true,
                "dry_run": false,
                "revision": *self.revision.borrow(),
                "label": label
            }))
        }
        fn undo(&self, args: &Value) -> Result<Value, String> {
            let steps = args["steps"].as_u64().unwrap_or(1);
            if self.history.borrow_mut().pop().is_none() {
                return Err("Nothing to undo".into());
            }
            *self.revision.borrow_mut() += 1;
            RuntimeEvents::emit(
                "document_undone",
                "ferroui://studio/document",
                json!({ "revision": *self.revision.borrow(), "steps": steps }),
            );
            Ok(json!({ "steps": steps, "revision": *self.revision.borrow() }))
        }
        fn redo(&self, args: &Value) -> Result<Value, String> {
            let steps = args["steps"].as_u64().unwrap_or(1);
            *self.revision.borrow_mut() += 1;
            RuntimeEvents::emit(
                "document_redone",
                "ferroui://studio/document",
                json!({ "revision": *self.revision.borrow(), "steps": steps }),
            );
            Ok(json!({ "steps": steps, "revision": *self.revision.borrow() }))
        }
    }

    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (_app, window, _panel, button, _text) = fixture();
    let browser = Rc::new(RefCell::new(Browser::new()));
    let target = browser.borrow_mut().register(&window.clone().upcast());
    let conn = browser.borrow_mut().connect(Some(&target)).unwrap();

    let send = |id: u64, method: &str, params: Value| -> Value {
        let msgs = Browser::handle_reentrant(
            &browser,
            conn,
            &json!({"id": id, "method": method, "params": params}).to_string(),
        );
        assert!(msgs[0].get("error").is_none(), "{method} failed: {msgs:?}");
        msgs[0]["result"].clone()
    };

    // 1. Combined tree mode in DOM.getDocument and FerroUI.getSnapshot.
    let doc = send(1, "DOM.getDocument", json!({ "depth": -1, "tree": "combined" }));
    assert_eq!(doc["root"]["nodeType"], 9);
    let btn_id = send(
        2,
        "DOM.querySelector",
        json!({ "nodeId": 1, "selector": "#clickMe" }),
    )["nodeId"]
        .as_u64()
        .unwrap();

    let snap = send(
        3,
        "FerroUI.getSnapshot",
        json!({ "tree": "combined", "includeSource": true }),
    );
    let snap_btn = snap["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["nodeId"] == btn_id)
        .expect("button in combined snapshot");
    assert_eq!(snap_btn["inVisualTree"], true);
    assert_eq!(snap_btn["inLogicalTree"], true);
    assert!(snap_btn["visualParentId"].is_u64());
    assert!(snap_btn["logicalParentId"].is_u64());

    // 2. CSS.getMatchedStylesForNode carries origin metadata and inherited list.
    let css = send(4, "CSS.getMatchedStylesForNode", json!({ "nodeId": btn_id }));
    assert!(css["matchedCSSRules"].is_array());
    assert!(css["inherited"].is_array());

    // 3. FerroUI.getComputedBounds & FerroUI.getStyleOrigins.
    let bounds = send(5, "FerroUI.getComputedBounds", json!({ "nodeId": btn_id }));
    assert_eq!(bounds["node_id"], btn_id);
    assert_eq!(bounds["local"]["bounds"]["width"], 120.0);
    assert_eq!(bounds["transform_to_window"].as_array().unwrap().len(), 6);

    let origins = send(
        6,
        "FerroUI.getStyleOrigins",
        json!({ "nodeId": btn_id, "properties": ["Width"], "includeInherited": true }),
    );
    assert_eq!(origins["node_id"], btn_id);
    assert!(origins["frames"].as_array().unwrap().iter().any(|f| f["origin"] == "local"));

    // 4. FerroUI.simulateInput runs reentrantly outside Browser borrow.
    let sim = send(
        7,
        "FerroUI.simulateInput",
        json!({ "nodeId": btn_id, "action": "pointer_move", "x": 10.0, "y": 10.0 }),
    );
    assert_eq!(sim["action"], "pointer_move");

    // 5. Studio commands fail explicitly when no DocumentBridge is registered.
    let no_bridge = Browser::handle_reentrant(
        &browser,
        conn,
        &json!({"id": 8, "method": "FerroUI.getStudioDocument", "params": {}}).to_string(),
    );
    assert!(no_bridge[0].get("error").is_some());

    // 6. Enable FerroUI events, register mock DocumentBridge, test all Studio CDP commands + push events.
    send(9, "FerroUI.enable", json!({}));
    let _bridge_guard = register_document_bridge(Rc::new(MockStudioBridge {
        revision: RefCell::new(0),
        source: RefCell::new("<Canvas Width=\"120\" />".into()),
        history: RefCell::new(Vec::new()),
    }));

    let studio_doc = send(10, "FerroUI.getStudioDocument", json!({}));
    assert_eq!(studio_doc["revision"], 0);

    let runtime_diff = send(11, "FerroUI.diffRuntimeToDocument", json!({}));
    assert_eq!(runtime_diff["has_changes"], true);

    // camelCase args (dryRun, expectedRevision) are normalized to snake_case for DocumentBridge!
    let preview = send(
        12,
        "FerroUI.applyDocumentDiff",
        json!({ "dryRun": true, "expectedRevision": 0, "label": "CDP dry run" }),
    );
    assert_eq!(preview["applied"], false);
    assert_eq!(preview["dry_run"], true);

    let committed = send(
        13,
        "FerroUI.applyDocumentDiff",
        json!({ "expectedRevision": 0, "label": "CDP commit" }),
    );
    assert_eq!(committed["applied"], true);
    assert_eq!(committed["revision"], 1);

    let hist = send(14, "FerroUI.getStudioHistory", json!({}));
    assert_eq!(hist["can_undo"], true);
    assert_eq!(hist["undo_count"], 1);

    let undone = send(15, "FerroUI.undoDocument", json!({ "steps": 1 }));
    assert_eq!(undone["revision"], 2);

    let redone = send(16, "FerroUI.redoDocument", json!({ "steps": 1 }));
    assert_eq!(redone["revision"], 3);

    // Polling CDP emits FerroUI.runtimeEvent and FerroUI.documentChanged notifications.
    let polled = browser.borrow_mut().poll(conn);
    assert!(
        polled.iter().any(|e| e["method"] == "FerroUI.runtimeEvent"),
        "expected FerroUI.runtimeEvent in {polled:?}"
    );
    assert!(
        polled
            .iter()
            .any(|e| e["method"] == "FerroUI.documentChanged"),
        "expected FerroUI.documentChanged in {polled:?}"
    );

    let events_res = send(17, "FerroUI.getRuntimeEvents", json!({ "after": 0 }));
    assert!(!events_res["events"].as_array().unwrap().is_empty());

    let _ = button;
    browser.borrow_mut().disconnect(conn);
}

#[test]
fn cdp_reentrant_capture_sequence_camel_case_and_strict_validation() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let window = Window::new();
    window.set_width(300.0);
    window.set_height(200.0);
    let btn = Button::new();
    btn.set_name(Some("ReBtn".into()));
    btn.set_width(100.0);
    btn.set_height(32.0);
    window.set_content(Some(Rc::new(btn.clone())));
    window.show();
    window.update_layout();

    let browser = Rc::new(std::cell::RefCell::new(Browser::new()));
    let target = browser.borrow_mut().register(&window.clone().upcast());
    let conn = browser.borrow_mut().connect(Some(&target)).unwrap();

    let call = |id: u64, method: &str, params: Value| -> Value {
        let msgs = Browser::handle_reentrant(
            &browser,
            conn,
            &json!({"id": id, "method": method, "params": params}).to_string(),
        );
        msgs[0].clone()
    };

    let _ = call(1, "DOM.getDocument", json!({ "depth": -1, "tree": "combined" }));
    let btn_id = call(2, "DOM.querySelector", json!({ "nodeId": 1, "selector": "#ReBtn" }))["result"]
        ["nodeId"]
        .as_u64()
        .unwrap();

    // 1. Reentrant FerroUI.captureFramebuffer works outside Browser borrow.
    let fb = call(
        3,
        "FerroUI.captureFramebuffer",
        json!({ "nodeId": btn_id, "format": "rgba8", "pumpFrame": true }),
    );
    assert!(fb.get("error").is_none(), "captureFramebuffer failed: {fb:?}");
    assert_eq!(fb["result"]["mimeType"], "application/octet-stream");
    assert!(fb["result"]["width"].as_u64().unwrap() > 0);

    // 2. FerroUI.simulateInput sequence normalizes nested camelCase step keys.
    let seq = call(
        4,
        "FerroUI.simulateInput",
        json!({
            "action": "sequence",
            "pumpFrame": true,
            "sequence": [
                { "nodeId": btn_id, "action": "pointer_move", "x": 5.0, "y": 5.0 },
                { "action": "pointer_leave", "windowCoordinates": true }
            ]
        }),
    );
    assert!(seq.get("error").is_none(), "sequence failed: {seq:?}");
    assert_eq!(seq["result"]["steps_executed"], 2);

    // 3. DOM.setAttributeValue emits property_changed RuntimeEvent.
    let mut cursor = ferroui_inspect::RuntimeEvents::latest_sequence();
    let set_res = call(
        5,
        "DOM.setAttributeValue",
        json!({ "nodeId": btn_id, "name": "Width", "value": "140" }),
    );
    assert!(set_res.get("error").is_none());
    let events = ferroui_inspect::RuntimeEvents::since(&mut cursor);
    assert!(events
        .iter()
        .any(|e| e.kind == "property_changed" && e.payload["property"] == "Width"));

    // 4. Invalid parameter types are rejected with -32602 (never silently ignored).
    let bad_node = call(
        6,
        "FerroUI.simulateInput",
        json!({ "nodeId": "not-an-int", "action": "pointer_move" }),
    );
    assert_eq!(bad_node["error"]["code"], -32602);
    let bad_props = call(
        7,
        "FerroUI.getStyleOrigins",
        json!({ "nodeId": btn_id, "properties": [123] }),
    );
    assert_eq!(bad_props["error"]["code"], -32602);

    browser.borrow_mut().disconnect(conn);
    window.close();
}





