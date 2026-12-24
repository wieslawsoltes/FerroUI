use crate::project_rust;
use ferroui_designer_core::{Document, TextPatch};
use ferroui_designer_tools::plan_panel_conversion;

#[test]
fn converts_a_named_panel_and_preserves_common_rust_source() {
    let source = r#"use ferroui_view::prelude::*;

fn earlier() -> Element { rsx! { TextBlock { text: "🧭" } } }
fn view() -> Element {
    rsx! { Grid {
        StackPanel { name: "Lane", width: width_hint(),
            spacing: /* retain the spacing note */ 8.0,
            orientation: Orientation::Horizontal,
            on_loaded: move |_| record_mount(),
            styles: [ferroui_view::style("TextBlock")],
            // Keep the entire child expression.
            Button { name: "Existing", content: make_label("🧪") }
        }
    } }
}
"#;
    let projection = project_rust(source, source.find("rsx! { Grid").unwrap()).unwrap();
    let current = Document::new(projection.xaml()).unwrap();
    let panel = current.ast().find_name("Lane").unwrap();
    let child = current.ast().find_name("Existing").unwrap();
    let values = [("Direction", "Row".into()), ("ColumnSpacing", "8".into())];
    let draft = plan_panel_conversion(&current, panel, "FlexPanel", &values).unwrap();
    let plan = projection
        .convert_panel(&current, &draft.draft, panel, draft.panel, &values)
        .unwrap();
    assert_eq!(
        TextPatch::apply_all(source, plan.patches).unwrap(),
        plan.authored_source
    );
    assert!(plan
        .authored_source
        .contains("::ferroui_view::prelude::FlexPanel {"));
    assert!(plan
        .authored_source
        .contains("direction: ::ferroui_controls::FlexDirection::Row,"));
    assert!(plan.authored_source.contains("column_spacing: 8.0,"));
    assert!(plan.authored_source.contains("width: width_hint(),"));
    assert!(plan
        .authored_source
        .contains("on_loaded: move |_| record_mount(),"));
    assert!(plan
        .authored_source
        .contains("styles: [ferroui_view::style(\"TextBlock\")],"));
    assert!(plan.authored_source.contains("// Keep the entire child expression.\n            Button { name: \"Existing\", content: make_label(\"🧪\") }"));
    assert!(plan
        .authored_source
        .contains("fn earlier() -> Element { rsx! { TextBlock { text: \"🧭\" } } }"));
    assert_eq!(
        plan.authored_source
            .matches("/* retain the spacing note */")
            .count(),
        1
    );
    assert!(!plan.authored_source.contains("orientation:"));
    assert_eq!(
        &plan.authored_source[plan.controls[&child].range()],
        "Button"
    );
    assert_eq!(
        &plan.authored_source[plan.controls[&draft.panel].range()],
        "::ferroui_view::prelude::FlexPanel"
    );
    assert!(plan.projected_source[plan.projected_starts[&draft.panel]..].starts_with("<FlexPanel"));
    assert!(!plan.controls.contains_key(&panel));
    assert!(projection
        .convert_panel(
            &current,
            &draft.draft,
            panel,
            draft.panel,
            &[("Direction", "Column".into())]
        )
        .is_err());
}

#[test]
fn preserves_shared_layout_fields_and_collection_tokens_on_crlf() {
    let source = r#"rsx! { ::ferroui_controls::/* keep the type path */WrapPanel {
    orientation(Orientation::Vertical),
    item_spacing: 6.0,
    children([
        rsx! { TextBlock { name: "Heading", text("Revenue") } },
        // A preserved explicit member.
        rsx! { Button { name: "Open", on_click: open } },
    ]),
} }"#
        .replace('\n', "\r\n");
    let projection = project_rust(&source, 0).unwrap();
    let current = Document::new(projection.xaml()).unwrap();
    let panel = current.ast().root();
    let values = [("Spacing", "4".into()), ("ReverseOrder", "true".into())];
    let draft = plan_panel_conversion(&current, panel, "ReversibleStackPanel", &values).unwrap();
    let plan = projection
        .convert_panel(&current, &draft.draft, panel, draft.panel, &values)
        .unwrap();
    assert!(plan
        .authored_source
        .contains("::ferroui_controls::/* keep the type path */ReversibleStackPanel"));
    assert!(plan
        .authored_source
        .contains("orientation(Orientation::Vertical),"));
    assert!(plan.authored_source.contains("spacing: 4.0,"));
    assert!(plan.authored_source.contains("reverse_order: true,"));
    assert!(!plan.authored_source.contains("item_spacing"));
    let children = source.split_once("    children([").unwrap().1;
    assert!(plan.authored_source.ends_with(children));
    assert_eq!(
        plan.authored_source.matches('\n').count(),
        plan.authored_source.matches("\r\n").count()
    );
}

#[test]
fn refuses_computed_retired_values_dynamic_lists_and_unmapped_typed_setters() {
    for (body, target) in [
        ("spacing: calculated_gap(), TextBlock {}", "WrapPanel"),
        ("spacing: 2.0, spacing: 4.0, TextBlock {}", "WrapPanel"),
        ("node_ref: panel_ref(), TextBlock {}", "FlexPanel"),
        (
            "on_horizontal_snap_points_changed: move |_| snap(), TextBlock {}",
            "WrapPanel",
        ),
        ("TextBlock {} { dynamic_child() }", "FlexPanel"),
        ("Border { Flex.grow: calculated_grow() }", "FlexPanel"),
    ] {
        let source = format!("rsx! {{ StackPanel {{ {body} }} }}");
        let projection = project_rust(&source, 0).unwrap();
        let current = Document::new(projection.xaml()).unwrap();
        let panel = current.ast().root();
        let draft = plan_panel_conversion(&current, panel, target, &[]).unwrap();
        assert!(
            projection
                .convert_panel(&current, &draft.draft, panel, draft.panel, &[])
                .is_err(),
            "{body}"
        );
    }
    let source = "rsx! { WrapPanel { orientation: runtime_orientation(), TextBlock {} } }";
    let projection = project_rust(source, 0).unwrap();
    let current = Document::new(projection.xaml()).unwrap();
    let panel = current.ast().root();
    let values = [("Orientation", "Horizontal".into())];
    let draft = plan_panel_conversion(&current, panel, "StackPanel", &values).unwrap();
    assert!(projection
        .convert_panel(&current, &draft.draft, panel, draft.panel, &values)
        .is_err());
}
