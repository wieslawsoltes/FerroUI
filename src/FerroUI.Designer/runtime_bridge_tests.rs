//! End-to-end tests for the bidirectional Designer Studio `DocumentBridge` exposed through
//! `ferroui-inspect`, `ferroui-mcp`, and `ferroui-devtools`.

use crate::{DesignerSession, DesignerWorkspace, PreviewStatus};
use ferroui_base::input::text_input::{TextInputContentType, TextInputOptions};
use ferroui_base::{Rect, Size};
use ferroui_controls::testing::{TestServices, UnitTestApplication};
use ferroui_controls::{Button, ContentControl, Control, TextBox, Window};
use ferroui_inspect::{execute, has_document_bridge, Inspector, Permissions, RuntimeEvents};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::rc::Rc;

const SAMPLE_XAML: &str = r#"<Canvas xmlns="https://github.com/ferroui" Width="480" Height="320">
  <Button Name="ActionBtn" Content="Run" Width="120" Height="36" Canvas.Left="20" Canvas.Top="24" />
  <TextBox Name="NameInput" Text="Alice" Width="180" Height="32" Canvas.Left="20" Canvas.Top="80" />
  <TextBox Name="SecretInput" Text="s3cr3t" PasswordChar="*" Width="180" Height="32" Canvas.Left="20" Canvas.Top="130" />
</Canvas>
"#;

fn read_write() -> Permissions {
    Permissions {
        allow_input: true,
        allow_property_writes: true,
    }
}

fn read_only() -> Permissions {
    Permissions {
        allow_input: false,
        allow_property_writes: false,
    }
}

fn mount_session(xaml: &str) -> (Ref<Window>, Rc<RefCell<DesignerSession>>, ferroui_inspect::DocumentBridgeGuard) {
    let preview_host = ContentControl::new();
    let window = Window::new();
    window.set_width(600.0);
    window.set_height(400.0);
    window.set_content(Some(Control::boxed(preview_host.clone())));
    window.show();
    window.measure(Size::new(600.0, 400.0));
    window.arrange(Rect::new(0.0, 0.0, 600.0, 400.0));

    let session = Rc::new(RefCell::new(
        DesignerSession::new(xaml, preview_host).expect("valid sample xaml"),
    ));
    assert!(matches!(
        session.borrow().preview_status(),
        PreviewStatus::Ready { .. }
    ));
    window.measure(Size::new(600.0, 400.0));
    window.arrange(Rect::new(0.0, 0.0, 600.0, 400.0));
    Inspector::shared().borrow_mut().register_root(&window);
    let guard = DesignerSession::register_document_bridge(&session);
    (window, session, guard)
}

use ferroui_base::Ref;

#[test]
fn bidirectional_runtime_diff_transactions_and_multi_step_undo_redo() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let (window, session, guard) = mount_session(SAMPLE_XAML);
    assert!(has_document_bridge());

    // 1. Inspect Studio document + bidirectional runtime <-> AST bindings.
    let doc = execute("studio_document", &json!({ "include_ast": true }), read_only()).unwrap();
    assert_eq!(doc["revision"], 0);
    assert!(doc["source"].as_str().unwrap().contains("ActionBtn"));
    let s2r = doc["bindings"]["source_to_runtime"].as_object().unwrap();
    let r2s = doc["bindings"]["runtime_to_source"].as_object().unwrap();
    assert!(!s2r.is_empty());
    assert_eq!(s2r.len(), r2s.len());

    let btn_source_id = session
        .borrow()
        .document()
        .ast()
        .find_name("ActionBtn")
        .unwrap();
    let btn_runtime_id = s2r[&btn_source_id.to_string()].as_u64().unwrap();

    // 2. Semantic inspection on the live preview node via the same Inspector node IDs.
    let bounds = execute(
        "get_computed_bounds",
        &json!({ "node_id": btn_runtime_id }),
        read_only(),
    )
    .unwrap();
    assert_eq!(bounds["node_id"], btn_runtime_id);
    assert_eq!(bounds["local"]["bounds"]["width"], 120.0);

    let origins = execute(
        "get_style_origins",
        &json!({ "node_id": btn_runtime_id, "properties": ["Width", "Height"] }),
        read_only(),
    )
    .unwrap();
    assert!(origins["frames"].as_array().unwrap().iter().any(|f| f["origin"] == "local"));

    // 3. Mutate live runtime control (including a password box that must NEVER be harvested).
    let secret_source_id = session
        .borrow()
        .document()
        .ast()
        .find_name("SecretInput")
        .unwrap();
    let secret_visual = session.borrow().preview.visual(secret_source_id).unwrap();
    let secret_tb = secret_visual.cast::<TextBox>().unwrap();
    TextInputOptions::set_content_type(&secret_tb.clone().upcast(), TextInputContentType::Password);
    secret_tb.set_text(Some("UpdatedSecret!"));

    execute(
        "set_property",
        &json!({ "node_id": btn_runtime_id, "property": "Width", "value": 210 }),
        read_write(),
    )
    .unwrap();

    // Harvest runtime-to-document diff.
    let diff = execute("studio_diff_runtime", &json!({}), read_only()).unwrap();
    assert_eq!(diff["has_changes"], true);
    let diffs = diff["differences"].as_array().unwrap();
    assert!(
        diffs
            .iter()
            .any(|d| d["source_id"] == btn_source_id && d["property"] == "Width"),
        "expected Width diff in {diffs:?}"
    );
    assert!(
        !diff.to_string().contains("UpdatedSecret!"),
        "password text leaked into studio_diff_runtime: {diff}"
    );

    // 4. Dry-run preview works even in read-only mode and leaves document & history untouched.
    let dry = execute(
        "studio_apply_diff",
        &json!({
            "from_runtime": true,
            "dry_run": true,
            "expected_revision": 0,
            "label": "Sync live button width"
        }),
        read_only(),
    )
    .unwrap();
    assert_eq!(dry["applied"], false);
    assert_eq!(dry["dry_run"], true);
    assert_eq!(dry["revision"], 0);
    assert!(dry["resulting_source"].as_str().unwrap().contains("Width=\"210\""));
    assert!(dry["unified_diff"].as_str().unwrap().contains("@@"));
    assert_eq!(session.borrow().document().revision(), 0);
    assert!(!session.borrow().can_undo());

    // Read-only permissions block actual commit, undo, and redo.
    assert!(execute(
        "studio_apply_diff",
        &json!({ "from_runtime": true, "label": "Blocked" }),
        read_only(),
    )
    .is_err());
    assert!(execute("studio_undo", &json!({}), read_only()).is_err());
    assert!(execute("studio_redo", &json!({}), read_only()).is_err());

    // 5. Commit harvested runtime diff with full undo history + RuntimeEvents emission.
    let mut event_cursor = RuntimeEvents::latest_sequence();
    let commit1 = execute(
        "studio_apply_diff",
        &json!({
            "from_runtime": true,
            "expected_revision": 0,
            "label": "Sync live button width"
        }),
        read_write(),
    )
    .unwrap();
    assert_eq!(commit1["applied"], true);
    assert_eq!(commit1["revision"], 1);
    assert!(session.borrow().authored_source().contains("Width=\"210\""));

    let events1 = RuntimeEvents::since(&mut event_cursor);
    assert!(
        events1
            .iter()
            .any(|e| e.kind == "document_changed" && e.payload["revision"] == 1),
        "expected document_changed event in {events1:?}"
    );

    // 6. Commit structured operations targeting runtime_node_id, name, and insert_child.
    let new_btn_runtime_id = commit1["bindings"]["source_to_runtime"]
        [&btn_source_id.to_string()]
        .as_u64()
        .unwrap();
    let commit2 = execute(
        "studio_apply_diff",
        &json!({
            "expected_revision": 1,
            "label": "Update caption and add badge",
            "operations": [
                {
                    "op": "set_property",
                    "runtime_node_id": new_btn_runtime_id,
                    "property": "Content",
                    "value": "Deploy"
                },
                {
                    "op": "set_property",
                    "name": "NameInput",
                    "property": "Text",
                    "value": "Bob"
                },
                {
                    "op": "insert_child",
                    "parent_source_id": session.borrow().document().ast().root(),
                    "source": "<TextBlock Name=\"Badge\" Text=\"New\" Canvas.Left=\"260\" Canvas.Top=\"24\" />"
                }
            ]
        }),
        read_write(),
    )
    .unwrap();
    assert_eq!(commit2["applied"], true);
    assert_eq!(commit2["revision"], 2);
    assert!(session.borrow().authored_source().contains("Content=\"Deploy\""));
    assert!(session.borrow().authored_source().contains("Text=\"Bob\""));
    assert!(session.borrow().authored_source().contains("Name=\"Badge\""));

    // 7. Commit via standard unified_diff.
    let before_rev2 = session.borrow().authored_source().to_owned();
    let proposed_rev3 = before_rev2.replace("Content=\"Deploy\"", "Content=\"Shipped\"");
    let udiff = session
        .borrow()
        .document()
        .unified_diff_to(&proposed_rev3, "Document.xaml");
    let commit3 = execute(
        "studio_apply_diff",
        &json!({
            "expected_revision": 2,
            "label": "Apply unified diff",
            "unified_diff": udiff
        }),
        read_write(),
    )
    .unwrap();
    assert_eq!(commit3["revision"], 3);
    assert!(session.borrow().authored_source().contains("Content=\"Shipped\""));

    // 8. Stale expected_revision and invalid batch rollback leave document & history intact.
    assert!(execute(
        "studio_apply_diff",
        &json!({
            "expected_revision": 1,
            "operations": [{ "op": "set_property", "name": "ActionBtn", "property": "Width", "value": "999" }]
        }),
        read_write(),
    )
    .is_err());
    assert!(execute(
        "studio_apply_diff",
        &json!({
            "expected_revision": 3,
            "operations": [
                { "op": "set_property", "name": "ActionBtn", "property": "Width", "value": "999" },
                { "op": "insert_child", "parent_source_id": session.borrow().document().ast().root(), "source": "<Broken" }
            ]
        }),
        read_write(),
    )
    .is_err());
    assert_eq!(session.borrow().document().revision(), 3);
    assert!(!session.borrow().authored_source().contains("Width=\"999\""));

    // 9. History stack inspection and atomic multi-step undo/redo restore both source & preview.
    let history = execute("studio_history", &json!({}), read_only()).unwrap();
    assert_eq!(history["revision"], 3);
    assert_eq!(history["can_undo"], true);
    assert_eq!(history["can_redo"], false);
    assert_eq!(history["undo_count"], 3);
    let undo_stack = history["undo_stack"].as_array().unwrap();
    assert_eq!(undo_stack[0]["label"], "Apply unified diff");
    assert_eq!(undo_stack[1]["label"], "Update caption and add badge");
    assert_eq!(undo_stack[2]["label"], "Sync live button width");

    // Undo 2 steps atomically -> back to revision 1 state (Width=210, Content=Run, no Badge).
    let undone = execute("studio_undo", &json!({ "steps": 2 }), read_write()).unwrap();
    assert_eq!(undone["steps"], 2);
    assert_eq!(undone["history"]["undo_count"], 1);
    assert_eq!(undone["history"]["redo_count"], 2);
    let src_after_undo = session.borrow().authored_source().to_owned();
    assert!(src_after_undo.contains("Width=\"210\""));
    assert!(src_after_undo.contains("Content=\"Run\""));
    assert!(!src_after_undo.contains("Name=\"Badge\""));
    let live_btn = session
        .borrow()
        .preview
        .visual(btn_source_id)
        .unwrap()
        .cast::<Button>()
        .unwrap();
    assert_eq!(live_btn.width(), 210.0);

    let events_undo = RuntimeEvents::since(&mut event_cursor);
    assert!(events_undo.iter().any(|e| e.kind == "document_undone"));

    // Redo 2 steps atomically -> back to Content="Shipped" and Badge restored.
    let redone = execute("studio_redo", &json!({ "steps": 2 }), read_write()).unwrap();
    assert_eq!(redone["steps"], 2);
    assert_eq!(redone["history"]["undo_count"], 3);
    assert_eq!(redone["history"]["redo_count"], 0);
    assert!(session.borrow().authored_source().contains("Content=\"Shipped\""));
    assert!(session.borrow().authored_source().contains("Name=\"Badge\""));

    let events_redo = RuntimeEvents::since(&mut event_cursor);
    assert!(events_redo.iter().any(|e| e.kind == "document_redone"));

    // 10. Dropping guard cleanly unregisters the bridge.
    drop(guard);
    assert!(!has_document_bridge());
    assert!(execute("studio_document", &json!({}), read_only()).is_err());

    window.close();
}

#[test]
fn designer_workspace_auto_registers_document_bridge_for_lifetime() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    assert!(!has_document_bridge());
    let workspace = DesignerWorkspace::new(SAMPLE_XAML).expect("workspace creates cleanly");
    assert!(has_document_bridge());
    let doc: Value = execute("studio_document", &json!({}), read_only()).unwrap();
    assert!(doc["source"].as_str().unwrap().contains("ActionBtn"));
    drop(workspace);
    assert!(!has_document_bridge());
}

#[test]
fn studio_diff_include_unchanged_and_source_id_parent_targeting() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let (window, session, _guard) = mount_session(SAMPLE_XAML);

    let root_source_id = session.borrow().document().ast().root();

    // 1. include_unchanged: true returns matching authored/runtime local properties.
    let diff = execute(
        "studio_diff_runtime",
        &json!({ "include_unchanged": true }),
        read_only(),
    )
    .unwrap();
    assert_eq!(
        diff["has_changes"],
        false,
        "unexpected diffs on freshly mounted document: {}",
        diff["differences"]
    );
    let unchanged = diff["unchanged"].as_array().expect("unchanged array");
    assert!(
        unchanged.iter().any(|u| u["property"] == "Width" && u["runtime_value"] == "120"),
        "expected Width=120 in unchanged: {unchanged:?}"
    );

    // 2. insert_child with `source_id` (and `parent`) resolves AST source IDs rather than runtime IDs!
    let inserted = execute(
        "studio_apply_diff",
        &json!({
            "label": "Insert via source_id",
            "operations": [
                {
                    "op": "insert_child",
                    "source_id": root_source_id,
                    "xaml": "<TextBlock Name=\"AddedBySourceId\" Text=\"OK\" />"
                }
            ]
        }),
        read_write(),
    )
    .unwrap();
    assert_eq!(inserted["applied"], true);
    assert!(session
        .borrow()
        .authored_source()
        .contains("Name=\"AddedBySourceId\""));

    window.close();
}

#[test]
fn studio_rust_rsx_document_bridge_dry_run_commit_and_undo() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let rsx_source = r#"fn before() {}
rsx! {
    StackPanel {
        TextBlock { name: "RsxTitle", text: "Hello RSX" },
        Button { name: "RsxBtn", content: "Go", width: 120.0 },
    }
}
fn after() {}"#;
    let preview_host = ContentControl::new();
    let window = Window::new();
    window.set_width(600.0);
    window.set_height(400.0);
    window.set_content(Some(Control::boxed(preview_host.clone())));
    window.show();
    window.measure(Size::new(600.0, 400.0));
    window.arrange(Rect::new(0.0, 0.0, 600.0, 400.0));
    let session = Rc::new(RefCell::new(
        DesignerSession::with_rust_source(
            rsx_source,
            preview_host,
            "file:///workspace/view.rs".to_owned(),
        )
        .expect("valid rsx source"),
    ));
    window.measure(Size::new(600.0, 400.0));
    window.arrange(Rect::new(0.0, 0.0, 600.0, 400.0));
    session.borrow_mut().refresh_runtime_mapping();
    Inspector::shared().borrow_mut().register_root(&window);
    let _guard = DesignerSession::register_document_bridge(&session);

    let doc = execute("studio_document", &json!({}), read_only()).unwrap();
    assert_eq!(doc["language"], "rust");
    let initial_rev = doc["revision"].as_u64().expect("initial revision");

    // Dry-run semantic edit on Rust/RSX document previews unified diff without mutating.
    let dry = execute(
        "studio_apply_diff",
        &json!({
            "label": "Preview RSX width",
            "dry_run": true,
            "operations": [
                { "op": "set_property", "name": "RsxBtn", "property": "Width", "value": "200" }
            ]
        }),
        read_only(),
    )
    .unwrap();
    assert_eq!(dry["applied"], false);
    assert_eq!(dry["dry_run"], true);
    assert!(dry["resulting_source"].as_str().unwrap().contains("200"));
    assert!(dry["unified_diff"].as_str().unwrap().contains("@@"));
    assert_eq!(session.borrow().document().revision(), initial_rev);

    // Commit semantic edit, verify undo history and undo/redo on RSX.
    let commit = execute(
        "studio_apply_diff",
        &json!({
            "label": "Update RSX width",
            "expected_revision": initial_rev,
            "operations": [
                { "op": "set_property", "name": "RsxBtn", "property": "Width", "value": "200" }
            ]
        }),
        read_write(),
    )
    .unwrap();
    assert_eq!(commit["applied"], true);
    assert!(session.borrow().authored_source().contains("200"));

    // Live runtime diff on RSX also produces a unified diff preview.
    let btn_src_id = session
        .borrow()
        .document()
        .ast()
        .elements()
        .find(|n| n.xaml_name() == Some("RsxBtn"))
        .unwrap()
        .id;
    let btn_vis = session
        .borrow()
        .preview
        .visual(btn_src_id)
        .unwrap()
        .cast::<Button>()
        .unwrap();
    btn_vis.set_width(240.0);
    let rdiff = execute("studio_diff_runtime", &json!({}), read_only()).unwrap();
    assert_eq!(rdiff["has_changes"], true);
    assert!(rdiff["unified_diff"].as_str().unwrap().contains("240"));

    // Undo restores original 120.0.
    let undone = execute("studio_undo", &json!({ "steps": 1 }), read_write()).unwrap();
    assert_eq!(undone["history"]["can_redo"], true);
    assert!(session.borrow().authored_source().contains("120.0"));

    window.close();
}

