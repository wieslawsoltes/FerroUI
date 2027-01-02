use super::*;
use ferroui_base::threading::{CancellationToken, Dispatcher};
use ferroui_controls::{AppBuilder, Application, Border, Button, StackPanel, TextBox, Window};
use ferroui_platform_integration::headless::{
    FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions, HeadlessUnitTestSession,
    HeadlessWindowExtensions,
};
use ferroui_markup_xaml::diagnostics::XamlSourceInfo;
use ferroui_platform_integration::SkiaApplicationExtensions;
use ferroui_themes_simple::SimpleTheme;
use std::cell::Cell;

#[path = "layout_sample_tests.rs"]
mod layout_sample_tests;
#[path = "property_trace_tests.rs"]
mod property_trace_tests;
#[path = "ui_profile_tests.rs"]
mod ui_profile_tests;

fn app() -> AppBuilder {
    AppBuilder::configure::<Application>()
        .use_skia()
        .use_headless(FerroHeadlessPlatformOptions {
            use_headless_drawing: false,
            ..Default::default()
        })
        .after_setup(|b| {
            b.instance()
                .unwrap()
                .styles()
                .add(SimpleTheme::new().as_style());
        })
}
fn run(f: impl FnOnce() + Send + 'static) {
    let session = HeadlessUnitTestSession::start_new(app);
    session
        .dispatch(f, CancellationToken::none())
        .wait()
        .unwrap();
    session.dispose();
}
/// An inspector with the permissions of a server, which the tests change.
struct Tester {
    inspector: Inspector,
    permissions: Permissions,
}
impl Tester {
    fn node_id(&mut self, object: &FerroObject) -> u64 {
        self.inspector.node_id(object)
    }
    fn execute(&mut self, name: &str, args: &Value) -> InspectResult {
        self.inspector.execute(name, args, self.permissions)
    }
}
fn fixture() -> (Ref<Window>, Ref<Button>, Ref<TextBox>, Tester) {
    let window = Window::new();
    window.set_width(320.0);
    window.set_height(200.0);
    let panel = StackPanel::new();
    let button = Button::new();
    button.set_name(Some("Action".into()));
    button.set_content(Some(Rc::new("Run".to_owned())));
    let text = TextBox::new();
    text.set_name(Some("Editor".into()));
    panel.children().add(button.clone().upcast::<Control>());
    panel.children().add(text.clone().upcast::<Control>());
    window.set_content(Some(Control::boxed(panel)));
    window.show();
    window.capture_rendered_frame();
    let mut inspector = Inspector::new();
    inspector.register_root(&window);
    let tester = Tester {
        inspector,
        permissions: Permissions {
            allow_input: true,
            allow_property_writes: true,
        },
    };
    (window, button, text, tester)
}
#[test]
fn stable_weak_ids_do_not_keep_controls_alive() {
    run(|| {
        let mut inspector = Inspector::new();
        let node = Border::new();
        let weak = node.downgrade();
        let id = inspector.node_id(&node);
        assert_eq!(id, inspector.node_id(&node));
        drop(node);
        assert!(weak.upgrade().is_none());
        assert!(inspector.resolve(id).is_err());
        let next = Border::new();
        assert_ne!(id, inspector.node_id(&next));
    });
}
#[test]
fn trees_search_and_layout_use_real_controls() {
    run(|| {
        let (window, button, _, mut inspector) = fixture();
        let id = inspector.node_id(&button);
        for tree in ["visual", "logical", "automation"] {
            let snapshot = inspector
                .execute(
                    "get_tree",
                    &json!({"tree":tree,"depth":3,"properties":["Width"]}),
                )
                .unwrap();
            assert_eq!(snapshot.as_array().unwrap().len(), 1);
            assert!(snapshot[0]["child_count"].as_u64().unwrap() > 0);
        }
        let found = inspector
            .execute(
                "find_elements",
                &json!({"selector":"Button#Action","text":"Run"}),
            )
            .unwrap();
        assert_eq!(found[0]["node_id"], id);
        assert!(found[0]["bounds"]["width"].as_f64().unwrap() > 0.0);
        assert_eq!(
            inspector
                .execute("find_elements", &json!({"selector":"Button:disabled"}))
                .unwrap(),
            json!([])
        );
        button.set_is_enabled(false);
        assert_eq!(
            inspector
                .execute("find_elements", &json!({"selector":"Button:disabled"}))
                .unwrap()[0]["node_id"],
            id
        );
        let shallow = inspector.execute("get_tree", &json!({"depth":0})).unwrap();
        assert!(shallow[0].get("children").is_none());
        window.close();
    });
}
#[test]
fn property_permissions_conversion_validation_and_sources() {
    run(|| {
        let (_window, button, _text, mut inspector) = fixture();
        let id = inspector.node_id(&button);
        inspector.permissions.allow_property_writes = false;
        assert!(inspector
            .execute(
                "set_property",
                &json!({"node_id":id,"property":"Width","value":75})
            )
            .is_err());
        inspector.permissions.allow_property_writes = true;
        let value = inspector
            .execute(
                "set_property",
                &json!({"node_id":id,"property":"Width","value":75}),
            )
            .unwrap();
        assert_eq!(button.width(), 75.0);
        assert_eq!(value[0]["priority"], "LocalValue");
        assert!(inspector
            .execute(
                "set_property",
                &json!({"node_id":id,"property":"Width","value":-1})
            )
            .is_err());
        assert!(inspector
            .execute(
                "set_property",
                &json!({"node_id":id,"property":"Bounds","value":"0,0,1,1"})
            )
            .is_err());
        inspector
            .execute(
                "set_property",
                &json!({"node_id":id,"property":"Width","clear":true}),
            )
            .unwrap();
        assert!(button.width().is_nan());
        assert!(inspector
            .execute(
                "set_property",
                &json!({"node_id":id,"property":"Name","value":"Renamed"})
            )
            .is_err());
        let editor = inspector.node_id(&_text);
        inspector
            .execute(
                "set_property",
                &json!({"node_id":editor,"property":"Text","value":"value"}),
            )
            .unwrap();
        assert_eq!(_text.text().as_deref(), Some("value"));
        inspector
            .execute(
                "set_property",
                &json!({"node_id":editor,"property":"Text","value":null}),
            )
            .unwrap();
        assert!(_text.text().is_none());
    });
}
#[test]
fn raw_click_keyboard_text_and_automation_drive_the_ui() {
    run(|| {
        let (window, button, text, mut inspector) = fixture();
        let id = inspector.node_id(&button);
        let editor = inspector.node_id(&text);
        let clicks = Rc::new(Cell::new(0));
        let count = clicks.clone();
        let _subscription = button.click(move |_, _| count.set(count.get() + 1));
        inspector.permissions.allow_input = false;
        assert!(inspector.execute("click", &json!({"node_id":id})).is_err());
        assert_eq!(clicks.get(), 0);
        inspector.permissions.allow_input = true;
        inspector.execute("click", &json!({"node_id":id})).unwrap();
        assert_eq!(clicks.get(), 1);
        inspector
            .execute("invoke_pattern", &json!({"node_id":id,"pattern":"invoke"}))
            .unwrap();
        Dispatcher::ui_thread().run_jobs(None);
        assert_eq!(clicks.get(), 2);
        inspector
            .execute("type_text", &json!({"node_id":editor,"text":"hello"}))
            .unwrap();
        assert_eq!(text.text().as_deref(), Some("hello"));
        inspector
            .execute("press_key", &json!({"node_id":editor,"key":"Ctrl+A"}))
            .unwrap();
        inspector
            .execute("type_text", &json!({"node_id":editor,"text":"replacement"}))
            .unwrap();
        assert_eq!(text.text().as_deref(), Some("replacement"));
        assert!(inspector
            .execute("invoke_pattern", &json!({"node_id":id,"pattern":"toggle"}))
            .is_err());
        window.close();
    });
}

#[test]
fn window_keyboard_follows_native_focus_and_requires_input_permission() {
    run(|| {
        let (window, button, text, mut inspector) = fixture();
        let window_id = inspector.node_id(&window);
        let button_id = inspector.node_id(&button);
        let focus = json!({"node_id":window_id,"input":{"kind":"focus"}});
        inspector.permissions.allow_input = false;
        assert_eq!(
            inspector.execute("window_keyboard", &focus).unwrap_err(),
            "Input is disabled"
        );
        inspector.permissions.allow_input = true;
        assert!(
            inspector
                .execute("window_keyboard", &json!({"node_id":button_id,"input":{"kind":"focus"}}))
                .is_err()
        );
        assert!(
            inspector
                .execute(
                    "window_keyboard",
                    &json!({"node_id":window_id,"input":{"kind":"focus","text":"ignored"}}),
                )
                .is_err()
        );
        inspector.execute("click", &json!({"node_id":button_id})).unwrap();
        assert_eq!(
            inspector.execute("window_keyboard", &focus).unwrap()["role"],
            "Button"
        );
        let key = |key| json!({"node_id":window_id,"input":{"kind":"key","key":key}});
        assert_eq!(
            inspector.execute("window_keyboard", &key("Tab")).unwrap()["role"],
            "Edit"
        );
        let insert = |text| json!({"node_id":window_id,"input":{"kind":"text","text":text}});
        inspector.execute("window_keyboard", &insert("Review")).unwrap();
        inspector.execute("window_keyboard", &key("Space")).unwrap();
        inspector.execute("window_keyboard", &insert("📝")).unwrap();
        assert_eq!(text.text().as_deref(), Some("Review 📝"));
        assert_eq!(
            inspector.execute("window_keyboard", &key("Shift+Tab")).unwrap()["role"],
            "Button"
        );
        window.close();
        assert!(inspector.execute("window_keyboard", &focus).is_err());
    });
}

#[test]
fn resources_styles_screenshots_waits_and_stats() {
    run(|| {
        let (window, button, _, mut inspector) = fixture();
        let id = inspector.node_id(&button);
        window.resources().add_value("Greeting", "hello".to_owned());
        let resources = inspector
            .execute(
                "get_resources",
                &json!({"node_id":id,"keys":["Greeting","Missing"]}),
            )
            .unwrap();
        assert_eq!(resources[0]["value"], "hello");
        assert_eq!(resources[1]["found"], false);
        assert!(!inspector
            .execute("get_styles", &json!({"node_id":id}))
            .unwrap()
            .as_array()
            .unwrap()
            .is_empty());
        let image = inspector
            .execute("screenshot", &json!({"scale":0.5}))
            .unwrap();
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(image["data"].as_str().unwrap())
            .unwrap();
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(image["width"], 160.0);
        assert_eq!(
            inspector
                .execute(
                    "wait_for",
                    &json!({"selector":"#Action","condition":"enabled"})
                )
                .unwrap()["matched"],
            true
        );
        assert_eq!(
            inspector
                .execute("wait_for", &json!({"name":"Missing","condition":"absent"}))
                .unwrap()["matched"],
            true
        );
        assert!(inspector
            .execute("wait_for", &json!({"condition":"property_equals"}))
            .is_err());
        assert_eq!(
            inspector
                .execute("get_frame_stats", &json!({}))
                .unwrap()
                .as_array()
                .unwrap()
                .len(),
            1
        );
        window.close();
    });
}
#[test]
fn schemas_reject_invalid_input_before_mutating() {
    let tools = tools();
    assert!(tools.iter().any(|tool| tool["name"] == "get_frame_stats"));
    let templates = tools.iter().find(|tool| tool["name"] == "get_template_sources").unwrap();
    assert_eq!(templates["annotations"]["readOnlyHint"], true);
    assert!(validate("get_template_sources", &json!({"node_id":1})).is_ok());
    assert!(validate("get_template_sources", &json!({})).is_err());
    for args in [
        json!({"node_id":0}),
        json!({"node_id":-1}),
        json!({"node_id":"1"}),
        json!({"node_id":1,"typo":true}),
    ] {
        assert!(validate("click", &args).is_err());
    }
    assert!(validate("get_tree", &json!({"depth":100})).is_err());
    assert!(validate("get_property_trace", &json!({"node_id":1,"property":false})).is_err());
    assert!(validate("screenshot", &json!({"scale":0})).is_err());
    assert!(validate("unknown", &json!({})).is_err());
}

#[test]
fn native_hits_and_compiler_locations_share_runtime_ids() {
    run(|| {
        use ferroui_base::diagnostics::{RsxSourceInfo, RsxSourceLocation};

        let (window, button, _, mut inspector) = fixture();
        let root = inspector.node_id(&window);
        let id = inspector.node_id(&button);
        assert!(inspector.execute("get_source", &json!({"node_id":id})).unwrap().is_null());
        let boxed: BoxedValue = Rc::new(button.clone());
        let compiled = RsxSourceInfo::new(file!(), env!("CARGO_MANIFEST_DIR"), RsxSourceLocation {
            element: (11, 19), invocation: (9, 5), index: 2, revision: Some(42),
        });
        button.clone().upcast::<FerroObject>().set_value(RsxSourceInfo::location_property(), Some(compiled));
        assert_eq!(inspector.execute("get_source", &json!({"node_id":id})).unwrap(), json!({
            "uri":compiled.source_uri().unwrap().as_str(), "language":"rust", "line":11, "column":19,
            "columnEncoding":"unicodeScalar", "invocation":{"line":9,"column":5,"index":2},
            "revision":"000000000000002a"
        }));
        XamlSourceInfo::set_xaml_source_info(&boxed, Some(XamlSourceInfo::new(3, 5, Some("/source/View.xaml"))));
        assert_eq!(inspector.execute("get_source", &json!({"node_id":id})).unwrap(),
            json!({"uri":"file:///source/View.xaml","line":3,"column":5}));
        XamlSourceInfo::set_xaml_source_info(&boxed, Some(XamlSourceInfo::new(4, 6, Some("/source/View.xaml")).with_source_revision(43)));
        assert_eq!(inspector.execute("get_source", &json!({"node_id":id})).unwrap(),
            json!({"uri":"file:///source/View.xaml","line":4,"column":6,"revision":"000000000000002b"}));
        let local = Point::new(button.bounds().width / 2.0, button.bounds().height / 2.0);
        let at = button.translate_point(local, &window.clone().upcast()).unwrap();
        let hits = inspector.execute("get_element_at", &json!({"node_id":root,"x":at.x,"y":at.y})).unwrap();
        assert!(hits.as_array().unwrap().iter().any(|node| node["node_id"] == id));
        window.close();
    });
}
#[test]
fn one_inspector_serves_the_tools_and_the_targets() {
    run(|| {
        let (window, button, _, _) = fixture();
        let shared = Inspector::shared();
        shared.borrow_mut().register_root(&window);
        let all = Permissions {
            allow_input: true,
            allow_property_writes: true,
        };
        let id = shared.borrow_mut().node_id(&button);
        let mut view = target::Target::new(&window.clone().upcast());
        assert_eq!(view.query(None, "#Action").unwrap(), vec![id]);
        let found = execute("find_elements", &json!({"name":"Action"}), all).unwrap();
        assert_eq!(found[0]["node_id"], id);
        // A highlight is left out of the trees of both. (The first highlight creates the adorner
        // layer of the window, which stays: compare with the highlight shown and hidden.)
        let count = |tree: &Value| -> usize {
            fn walk(node: &Value) -> usize {
                1 + node["children"]
                    .as_array()
                    .map_or(0, |c| c.iter().map(walk).sum())
            }
            tree.as_array().unwrap().iter().map(walk).sum()
        };
        view.highlight(id).unwrap();
        let shown = (
            view.snapshot().unwrap().len(),
            count(&execute("get_tree", &json!({"depth":64}), all).unwrap()),
        );
        view.hide_highlight();
        let hidden = (
            view.snapshot().unwrap().len(),
            count(&execute("get_tree", &json!({"depth":64}), all).unwrap()),
        );
        assert_eq!(shown, hidden);
        // Listing the resources of an element does not give it a dictionary.
        assert!(button.resources_if_created().is_none());
        execute("get_resources", &json!({"node_id":id}), all).unwrap();
        assert!(button.resources_if_created().is_none());
        // Malformed selectors are refused before the framework parses them.
        assert!(execute("find_elements", &json!({"selector":"> Button"}), all).is_err());
        window.close();
    });
}

#[test]
fn combined_tree_computed_bounds_and_style_origins_report_full_semantics() {
    run(|| {
        use ferroui_base::input::text_input::{TextInputContentType, TextInputOptions};
        use ferroui_base::styling::{Setter, Style};
        use ferroui_base::Thickness;

        let (window, button, text, mut inspector) = fixture();
        let button_id = inspector.node_id(&button);
        let text_id = inspector.node_id(&text);

        // Attach XAML source location and local + styled values to exercise origins.
        let boxed_btn: BoxedValue = Rc::new(button.clone());
        XamlSourceInfo::set_xaml_source_info(
            &boxed_btn,
            Some(XamlSourceInfo::new(12, 5, Some("/app/MainView.xaml"))),
        );
        button.set_width(140.0);
        button.set_margin(Thickness::new(4.0, 6.0, 8.0, 10.0));
        button.set_padding(Thickness::new(2.0, 3.0, 4.0, 5.0));

        // Add a window-level style targeting Button to verify non-local frame classification.
        let style = Style::new();
        style.set_selector(Some(ferroui_base::styling::Selectors::of_type::<Button>()));
        style.setters().add(Setter::new(
            ferroui_base::layout::Layoutable::min_height_property(),
            32.0_f64,
        ));
        window.styles().add(style);
        window.update_layout();
        window.capture_rendered_frame();

        // 1. Combined logical + visual tree with bounds and source locations.
        let combined = inspector
            .execute(
                "get_tree",
                &json!({
                    "tree": "combined",
                    "depth": 8,
                    "include_source": true,
                    "include_bounds": true
                }),
            )
            .unwrap();
        fn find_node<'a>(nodes: &'a [Value], id: u64) -> Option<&'a Value> {
            for node in nodes {
                if node["node_id"].as_u64() == Some(id) {
                    return Some(node);
                }
                if let Some(children) = node["children"].as_array() {
                    if let Some(found) = find_node(children, id) {
                        return Some(found);
                    }
                }
            }
            None
        }
        let btn_node = find_node(combined.as_array().unwrap(), button_id)
            .expect("button must appear in combined tree");
        assert_eq!(btn_node["in_visual_tree"], true);
        assert_eq!(btn_node["in_logical_tree"], true);
        assert!(btn_node["visual_parent_id"].is_u64());
        assert!(btn_node["logical_parent_id"].is_u64());
        assert!(btn_node["visual_children"].is_array());
        assert!(btn_node["logical_children"].is_array());
        assert_eq!(btn_node["source"]["uri"], "file:///app/MainView.xaml");
        assert_eq!(btn_node["source"]["line"], 12);
        assert!(btn_node["bounds"]["width"].as_f64().unwrap() >= 140.0);

        // 2. Computed bounds with local/window/physical boxes, DPI, affine matrix, and layout state.
        let bounds = inspector
            .execute("get_computed_bounds", &json!({ "node_id": button_id }))
            .unwrap();
        assert_eq!(bounds["node_id"], button_id);
        assert!(bounds["dpi_scale"].as_f64().unwrap() > 0.0);
        assert_eq!(bounds["local"]["bounds"]["width"].as_f64().unwrap(), 140.0);
        assert!(bounds["window"]["bounds"]["width"].as_f64().unwrap() >= 140.0);
        assert!(bounds["physical"]["bounds"]["width"].as_f64().unwrap() >= 140.0);
        assert_eq!(bounds["thickness"]["margin"]["left"], 4.0);
        assert_eq!(bounds["thickness"]["margin"]["bottom"], 10.0);
        assert_eq!(bounds["thickness"]["padding"]["left"], 2.0);
        assert_eq!(bounds["thickness"]["padding"]["bottom"], 5.0);
        assert_eq!(bounds["transform_to_window"].as_array().unwrap().len(), 6);
        assert_eq!(bounds["layout"]["is_visible"], true);
        assert_eq!(bounds["layout"]["is_measure_valid"], true);
        assert_eq!(bounds["layout"]["is_arrange_valid"], true);

        // 3. Style origins: frames, per-property effective origins, contributors, inherited styles.
        let origins = inspector
            .execute(
                "get_style_origins",
                &json!({
                    "node_id": button_id,
                    "properties": ["Width", "MinHeight", "FontSize"],
                    "include_inherited": true
                }),
            )
            .unwrap();
        assert_eq!(origins["node_id"], button_id);
        assert_eq!(origins["source"]["uri"], "file:///app/MainView.xaml");
        let frames = origins["frames"].as_array().unwrap();
        assert!(!frames.is_empty());
        assert!(frames.iter().any(|f| f["origin"] == "local"));
        let props = origins["properties"].as_array().unwrap();
        let width_prop = props.iter().find(|p| p["property"] == "Width").unwrap();
        assert_eq!(width_prop["origin"], "local");
        assert!(!width_prop["contributors"].as_array().unwrap().is_empty());
        let min_h_prop = props.iter().find(|p| p["property"] == "MinHeight").unwrap();
        assert_eq!(min_h_prop["origin"], "style");
        assert!(origins["inherited"].is_array());

        // 4. Password redaction in get_style_origins.
        text.set_password_char('*');
        TextInputOptions::set_content_type(&text.clone().upcast(), TextInputContentType::Password);
        text.set_text(Some("TopSecret99"));
        let pwd_origins = inspector
            .execute(
                "get_style_origins",
                &json!({ "node_id": text_id, "properties": ["Text"] }),
            )
            .unwrap();
        assert!(
            !pwd_origins.to_string().contains("TopSecret99"),
            "password leaked in style origins: {pwd_origins}"
        );

        window.close();
    });
}

#[test]
fn headless_simulate_input_and_live_framebuffer_capture_work_end_to_end() {
    run(|| {
        let (window, button, text, mut inspector) = fixture();
        let window_id = inspector.node_id(&window);
        let button_id = inspector.node_id(&button);
        let text_id = inspector.node_id(&text);

        let clicks = Rc::new(Cell::new(0));
        let count = clicks.clone();
        let _sub = button.click(move |_, _| count.set(count.get() + 1));

        // Permission check: simulate_input requires allow_input.
        inspector.permissions.allow_input = false;
        assert!(inspector
            .execute(
                "simulate_input",
                &json!({ "node_id": button_id, "action": "click" })
            )
            .is_err());
        inspector.permissions.allow_input = true;

        // Native ferroui-headless click + double_click + drag + text + key_press + wheel + touch + pump_frame.
        let click_res = inspector
            .execute(
                "simulate_input",
                &json!({ "node_id": button_id, "action": "click", "pump_frame": true }),
            )
            .unwrap();
        assert_eq!(click_res["backend"], "ferroui-headless");
        assert_eq!(click_res["action"], "click");
        assert_eq!(clicks.get(), 1);

        let dbl = inspector
            .execute(
                "simulate_input",
                &json!({ "node_id": button_id, "action": "double_click" }),
            )
            .unwrap();
        assert_eq!(dbl["backend"], "ferroui-headless");
        assert!(clicks.get() >= 2);

        let typed = inspector
            .execute(
                "simulate_input",
                &json!({ "node_id": text_id, "action": "text", "text": "headless-bridge" }),
            )
            .unwrap();
        assert_eq!(typed["backend"], "ferroui-headless");
        assert_eq!(text.text().as_deref(), Some("headless-bridge"));

        inspector
            .execute(
                "simulate_input",
                &json!({ "node_id": text_id, "action": "key_press", "key": "Ctrl+A" }),
            )
            .unwrap();
        inspector
            .execute(
                "simulate_input",
                &json!({ "node_id": text_id, "action": "text", "text": "replaced" }),
            )
            .unwrap();
        assert_eq!(text.text().as_deref(), Some("replaced"));

        let drag = inspector
            .execute(
                "simulate_input",
                &json!({
                    "node_id": window_id,
                    "action": "drag",
                    "x": 10.0,
                    "y": 10.0,
                    "to_x": 60.0,
                    "to_y": 40.0,
                    "steps": 4
                }),
            )
            .unwrap();
        assert_eq!(drag["backend"], "ferroui-headless");

        let wheel = inspector
            .execute(
                "simulate_input",
                &json!({ "node_id": window_id, "action": "wheel", "delta_x": 0.0, "delta_y": -1.0 }),
            )
            .unwrap();
        assert_eq!(wheel["backend"], "ferroui-headless");

        for action in ["touch_down", "touch_move", "touch_up"] {
            let touch = inspector
                .execute(
                    "simulate_input",
                    &json!({ "node_id": window_id, "action": action, "x": 20.0, "y": 20.0, "touch_id": 7 }),
                )
                .unwrap();
            assert_eq!(touch["backend"], "ferroui-headless");
        }

        let pumped = inspector
            .execute(
                "simulate_input",
                &json!({ "node_id": window_id, "action": "pump_frame" }),
            )
            .unwrap();
        assert_eq!(pumped["ok"], true);
        assert_eq!(pumped["action"], "pump_frame");

        // Live framebuffer capture via shared execute() (exercises prepare + run outside borrow).
        let shared = Inspector::shared();
        shared.borrow_mut().register_root(&window);
        let shared_window_id = shared.borrow_mut().node_id(&window);
        let shared_button_id = shared.borrow_mut().node_id(&button);
        let perms = Permissions {
            allow_input: true,
            allow_property_writes: true,
        };

        let png_fb = execute(
            "capture_framebuffer",
            &json!({ "node_id": shared_window_id, "format": "png", "pump_frame": true }),
            perms,
        )
        .unwrap();
        assert_eq!(png_fb["mimeType"], "image/png");
        assert!(png_fb["width"].as_u64().unwrap() > 0);
        assert!(png_fb["height"].as_u64().unwrap() > 0);
        assert_eq!(png_fb["pixel_hash"].as_str().unwrap().len(), 16);
        assert!(png_fb["backend"].as_str().is_some());
        let png_bytes = base64::engine::general_purpose::STANDARD
            .decode(png_fb["data"].as_str().unwrap())
            .unwrap();
        assert_eq!(&png_bytes[..8], b"\x89PNG\r\n\x1a\n");

        // Cropped RGBA8 framebuffer of a specific child node.
        let rgba_fb = execute(
            "capture_framebuffer",
            &json!({
                "node_id": shared_button_id,
                "format": "rgba8",
                "clip": { "x": 0.0, "y": 0.0, "width": 16.0, "height": 12.0 }
            }),
            perms,
        )
        .unwrap();
        assert_eq!(rgba_fb["mimeType"], "application/octet-stream");
        let raw_bytes = base64::engine::general_purpose::STANDARD
            .decode(rgba_fb["data"].as_str().unwrap())
            .unwrap();
        let rw = rgba_fb["width"].as_u64().unwrap() as usize;
        let rh = rgba_fb["height"].as_u64().unwrap() as usize;
        assert_eq!(raw_bytes.len(), rw * rh * 4);

        // RuntimeEvents ring recorded input & framebuffer events.
        let events = execute("get_runtime_events", &json!({ "after": 0 }), perms).unwrap();
        let list = events["events"].as_array().unwrap();
        assert!(list.iter().any(|e| e["kind"] == "input_injected"));
        assert!(list.iter().any(|e| e["kind"] == "framebuffer_captured"));

        window.close();
    });
}

#[test]
fn framebuffer_opaque_alpha_and_straight_alpha_png_unpremultiplication() {
    use ferroui_base::platform::{AlphaFormat, PixelFormats};

    // BGRA8888 opaque buffer with garbage alpha=0 must normalize to RGBA with alpha=255.
    let bgra_opaque = vec![10u8, 20, 30, 0, 40, 50, 60, 0];
    let rgba_opaque = crate::framebuffer::to_rgba8(
        &bgra_opaque,
        2,
        1,
        8,
        PixelFormats::BGRA8888,
        AlphaFormat::Opaque,
    );
    assert_eq!(rgba_opaque, vec![30, 20, 10, 255, 60, 50, 40, 255]);

    // RGBA8888 opaque buffer with alpha=0 also normalizes alpha to 255.
    let rgba_zero = vec![12u8, 34, 56, 0];
    let rgba_fixed = crate::framebuffer::to_rgba8(
        &rgba_zero,
        1,
        1,
        4,
        PixelFormats::RGBA8888,
        AlphaFormat::Opaque,
    );
    assert_eq!(rgba_fixed, vec![12, 34, 56, 255]);

    // Fallback PNG encoder must unpremultiply premultiplied RGBA pixels into straight alpha.
    // Premultiplied (64, 128, 32, 128) -> straight ((64*255+64)/128 = 128, (128*255+64)/128 = 255, (32*255+64)/128 = 64, 128).
    let premul = vec![64u8, 128, 32, 128, 0, 0, 0, 0];
    let png = crate::framebuffer::encode_uncompressed_png(&premul, 2, 1, AlphaFormat::Premul);
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    // Locate IDAT chunk payload: 8-byte sig + 25-byte IHDR (4 len + 4 type + 13 data + 4 crc) = offset 33.
    let idat_offset = 8 + (4 + 4 + 13 + 4);
    assert_eq!(&png[idat_offset + 4..idat_offset + 8], b"IDAT");
    // Inside IDAT: 2-byte zlib header (0x78, 0x01) + 5-byte stored block header = +7 bytes -> raw scanline.
    let scanline_start = idat_offset + 8 + 7;
    assert_eq!(png[scanline_start], 0); // filter byte None
    assert_eq!(
        &png[scanline_start + 1..scanline_start + 9],
        &[128, 255, 64, 128, 0, 0, 0, 0]
    );
}

#[test]
fn simulate_input_sequence_pointer_leave_child_clip_and_password_key_redaction() {
    use base64::Engine;
    use ferroui_controls::{Button, StackPanel, TextBox, Window};

    run(|| {
        let window = Window::new();
        window.set_width(360.0);
        window.set_height(260.0);

        let panel = StackPanel::new();
        let button = Button::new();
        button.set_name(Some("SeqBtn".into()));
        button.set_content(Some(Rc::new("Seq".to_owned())));
        button.set_width(120.0);
        button.set_height(36.0);
        let clicks = Rc::new(Cell::new(0usize));
        let c = clicks.clone();
        let _sub = button.click(move |_, _| c.set(c.get() + 1));

        let textbox = TextBox::new();
        textbox.set_name(Some("SeqInput".into()));
        textbox.set_width(180.0);
        textbox.set_height(32.0);

        let password = TextBox::new();
        password.set_name(Some("SecretBox".into()));
        password.set_password_char('*');
        password.set_width(180.0);
        password.set_height(32.0);

        panel.children().add(button.clone());
        panel.children().add(textbox.clone());
        panel.children().add(password.clone());
        window.set_content(Some(Control::boxed(panel)));
        window.show();
        window.capture_rendered_frame();

        let shared = Inspector::shared();
        shared.borrow_mut().register_root(&window);
        let win_id = shared.borrow_mut().node_id(&window);
        let btn_id = shared.borrow_mut().node_id(&button);
        let tb_id = shared.borrow_mut().node_id(&textbox);
        let pw_id = shared.borrow_mut().node_id(&password);
        let perms = Permissions {
            allow_input: true,
            allow_property_writes: true,
        };

        // 1. Batched multi-step sequence: click button + type into textbox + pointer_leave + pump_frame.
        let seq = execute(
            "simulate_input",
            &json!({
                "node_id": win_id,
                "action": "sequence",
                "pump_frame": true,
                "sequence": [
                    { "node_id": btn_id, "action": "click" },
                    { "node_id": tb_id, "action": "text", "text": "batched" },
                    { "node_id": win_id, "action": "pointer_leave" }
                ]
            }),
            perms,
        )
        .unwrap();
        assert_eq!(seq["ok"], true);
        assert_eq!(seq["action"], "sequence");
        assert_eq!(seq["steps_executed"], 3);
        assert_eq!(clicks.get(), 1);
        assert_eq!(textbox.text().as_deref(), Some("batched"));

        // Nested sequence must be rejected.
        assert!(execute(
            "simulate_input",
            &json!({
                "node_id": win_id,
                "action": "sequence",
                "sequence": [{ "action": "sequence", "sequence": [] }]
            }),
            perms,
        )
        .is_err());

        // 2. Password control key_press must redact key name in RuntimeEvents.
        let mut cursor = RuntimeEvents::latest_sequence();
        execute(
            "simulate_input",
            &json!({ "node_id": pw_id, "action": "key_press", "key": "S" }),
            perms,
        )
        .unwrap();
        let evs = RuntimeEvents::since(&mut cursor);
        let key_ev = evs
            .iter()
            .find(|e| e.kind == "input_injected" && e.payload["action"] == "key_press")
            .expect("input_injected event");
        assert_eq!(key_ev.payload["key"], "[redacted]");

        // 3. Child-node local clip vs window_coordinates clip and invalid scale rejection.
        let child_clip = execute(
            "capture_framebuffer",
            &json!({
                "node_id": tb_id,
                "format": "rgba8",
                "clip": { "x": 2.0, "y": 2.0, "width": 20.0, "height": 10.0 }
            }),
            perms,
        )
        .unwrap();
        assert!(child_clip["width"].as_u64().unwrap() >= 20);
        let raw = base64::engine::general_purpose::STANDARD
            .decode(child_clip["data"].as_str().unwrap())
            .unwrap();
        assert_eq!(
            raw.len(),
            child_clip["width"].as_u64().unwrap() as usize
                * child_clip["height"].as_u64().unwrap() as usize
                * 4
        );
        assert!(execute(
            "capture_framebuffer",
            &json!({ "node_id": win_id, "scale": 0.0 }),
            perms,
        )
        .is_err());

        // 4. DocumentBridge attach & detach events and non-clobbering replacement semantics.
        struct DummyBridge;
        impl DocumentBridge for DummyBridge {
            fn get_document(&self, _: &Value) -> Result<Value, String> { Ok(json!({})) }
            fn get_history(&self, _: &Value) -> Result<Value, String> { Ok(json!({})) }
            fn diff_runtime(&self, _: &Value) -> Result<Value, String> { Ok(json!({})) }
            fn apply_diff(&self, _: &Value) -> Result<Value, String> { Ok(json!({})) }
            fn undo(&self, _: &Value) -> Result<Value, String> { Ok(json!({})) }
            fn redo(&self, _: &Value) -> Result<Value, String> { Ok(json!({})) }
        }
        let mut bridge_cursor = RuntimeEvents::latest_sequence();
        let g1 = register_document_bridge(Rc::new(DummyBridge));
        assert!(has_document_bridge());
        let g2 = register_document_bridge(Rc::new(DummyBridge));
        drop(g1); // dropping superseded guard must not detach g2 or emit detached
        assert!(has_document_bridge());
        let mid_events = RuntimeEvents::since(&mut bridge_cursor);
        assert!(!mid_events.iter().any(|e| e.kind == "studio_bridge_detached"));
        drop(g2);
        assert!(!has_document_bridge());
        let end_events = RuntimeEvents::since(&mut bridge_cursor);
        assert!(end_events.iter().any(|e| e.kind == "studio_bridge_detached"));

        window.close();
    });
}


