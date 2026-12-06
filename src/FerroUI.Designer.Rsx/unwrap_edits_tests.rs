use crate::project_rust;
use ferroui_designer_core::{Document, Edit, NodeId, TextPatch};

#[test]
fn lifts_original_children_and_comments_with_their_surviving_source_ranges() {
    let source = r#"fn unrelated() -> Element { rsx! { TextBlock { text: "🧭" } } }
fn view() -> Element {
    rsx! { Grid {
        TextBlock { name: "Before" }
        StackPanel { spacing: /* tracked gap */ 8.0,
            // Before the first child
            Button { name: "Open",
                content: make_label("🧪"),
                on_click: move |_| inspect_record(),
            }
            // Between the children
            Border { name: "Card",
                TextBlock { text: r"Keep this
    raw text" }
            }
            // After the last child
        }
        TextBlock { name: "After" }
    } }
}
"#;
    let projection = project_rust(source, source.find("rsx! { Grid").unwrap()).unwrap();
    let current = Document::new(projection.xaml()).unwrap();
    let parent = current.ast().root();
    let wrapper = current.ast().element_children(parent)[1];
    let opened = current.ast().find_name("Open").unwrap();
    let card = current.ast().find_name("Card").unwrap();
    let draft = lift(&current, parent, wrapper, 1);
    let plan = projection.unwrap_layout(&current, &draft, wrapper).unwrap();
    assert_eq!(plan.patches.len(), 1);
    assert_eq!(
        TextPatch::apply_all(source, plan.patches).unwrap(),
        plan.authored_source
    );
    assert!(
        plan.authored_source
            .starts_with("fn unrelated() -> Element { rsx! { TextBlock { text: \"🧭\" } } }")
    );
    assert!(plan.authored_source.contains("        Button { name: \"Open\",\n            content: make_label(\"🧪\"),\n            on_click: move |_| inspect_record(),"));
    assert!(
        plan.authored_source
            .contains("r\"Keep this\n    raw text\"")
    );
    assert!(!plan.authored_source.contains("StackPanel { spacing:"));
    for comment in [
        "/* tracked gap */",
        "// Before the first child",
        "// Between the children",
        "// After the last child",
    ] {
        assert_eq!(plan.authored_source.matches(comment).count(), 1);
    }
    assert_eq!(
        &plan.authored_source[plan.controls[&opened].range()],
        "Button"
    );
    assert_eq!(
        &plan.authored_source[plan.controls[&card].range()],
        "Border"
    );
    assert!(!plan.controls.contains_key(&wrapper));
    assert!(plan.projected_source[plan.projected_starts[&card]..].starts_with("<Border"));
}

#[test]
fn lifts_typed_collection_members_and_keeps_crlf_and_dynamic_neighbors() {
    let source = r#"rsx! { Grid {
    children: [
        runtime_head(),
        rsx! { StackPanel { children: [
            rsx! { TextBlock { name: "Heading", text("Revenue") } },
            // Retain the comment 🧭
            rsx! { Button { name: "Open", on_click: open } },
        ] } },
        runtime_tail(),
    ],
} }"#
        .replace('\n', "\r\n");
    let projection = project_rust(&source, 0).unwrap();
    let current = Document::new(projection.xaml()).unwrap();
    let parent = current.ast().root();
    let wrapper = current.ast().element_children(parent)[0];
    let draft = lift(&current, parent, wrapper, 0);
    let plan = projection.unwrap_layout(&current, &draft, wrapper).unwrap();
    assert_eq!(
        plan.authored_source.matches('\n').count(),
        plan.authored_source.matches("\r\n").count()
    );
    assert!(plan.authored_source.contains(
        "runtime_head(),\r\n        rsx! { TextBlock { name: \"Heading\", text(\"Revenue\") } },"
    ));
    assert!(plan.authored_source.contains("// Retain the comment 🧭\r\n        rsx! { Button { name: \"Open\", on_click: open } },\r\n        runtime_tail(),"));
    assert!(!plan.authored_source.contains("StackPanel"));
    let reparsed = project_rust(&plan.authored_source, 0).unwrap();
    assert_eq!(reparsed.omitted_count, projection.omitted_count);
}

#[test]
fn rejects_wrappers_with_identity_chrome_or_computed_children() {
    for body in [
        "name: \"Keep\", TextBlock {}",
        "background: \"Red\", TextBlock {}",
        "spacing: compute_spacing(), TextBlock {}",
        "on_test: move |_| notify(), TextBlock {}",
        "TextBlock {} { dynamic_child() }",
    ] {
        let source = format!("rsx! {{ Grid {{ StackPanel {{ {body} }} }} }}");
        let projection = project_rust(&source, 0).unwrap();
        let current = Document::new(projection.xaml()).unwrap();
        let parent = current.ast().root();
        let wrapper = current.ast().element_children(parent)[0];
        let draft = lift(&current, parent, wrapper, 0);
        assert!(
            projection.unwrap_layout(&current, &draft, wrapper).is_err(),
            "{body}"
        );
    }
}

#[test]
fn lifts_mapped_children_with_checked_canvas_anchors_and_original_rust_expressions() {
    let source = r#"rsx! { Canvas {
    Border { name: "Before", Canvas.left: 3.0 }
    StackPanel { Canvas.left: 20.0, spacing: 6.0,
        // Keep this note next to the promoted button.
        Button {
            name: "Open",
            Canvas.left: /* current position */ 5.0,
            Canvas.right: 4.0,
            content: make_label("🧪"),
            on_click: open,
        }
        Border {
            name: "Card",
            TextBlock { text: "A child" }
        }
    }
} }"#
        .replace('\n', "\r\n");
    let projection = project_rust(&source, 0).unwrap();
    let current = Document::new(projection.xaml()).unwrap();
    let parent = current.ast().root();
    let wrapper = current.ast().element_children(parent)[1];
    let button = current.ast().find_name("Open").unwrap();
    let border = current.ast().find_name("Card").unwrap();
    let sibling = current.ast().find_name("Before").unwrap();
    let mut draft = lift(&current, parent, wrapper, 1);
    let edits = vec![
        anchor(button, "Canvas.Left", "25"),
        anchor(button, "Canvas.Top", "10"),
        Edit::RemoveAttribute {
            node: button,
            name: "Canvas.Right".into(),
        },
        anchor(border, "Canvas.Left", "20"),
        anchor(border, "Canvas.Top", "50"),
    ];
    draft
        .apply("Retain Canvas positions", edits.clone())
        .unwrap();
    let plan = projection
        .unwrap_layout_with_attributes(&current, &draft, wrapper, &edits)
        .unwrap();
    assert_eq!(plan.patches.len(), 1);
    assert_eq!(
        TextPatch::apply_all(&source, plan.patches).unwrap(),
        plan.authored_source
    );
    assert!(
        plan.authored_source
            .contains("Border { name: \"Before\", Canvas.left: 3.0 }")
    );
    assert!(plan.authored_source.contains("    Button {\r\n        Canvas.top: 10.0,\r\n        name: \"Open\",\r\n        Canvas.left: /* current position */ 25.0,"));
    assert!(
        plan.authored_source
            .contains("        content: make_label(\"🧪\"),\r\n        on_click: open,")
    );
    assert!(plan.authored_source.contains("    Border {\r\n        Canvas.left: 20.0,\r\n        Canvas.top: 50.0,\r\n        name: \"Card\","));
    assert_eq!(
        plan.authored_source
            .matches("// Keep this note next to the promoted button.")
            .count(),
        1
    );
    assert_eq!(
        plan.authored_source.matches('\n').count(),
        plan.authored_source.matches("\r\n").count()
    );
    assert!(!plan.authored_source.contains("Canvas.right"));
    assert!(!plan.authored_source.contains("StackPanel"));
    for (node, kind) in [(button, "Button"), (border, "Border"), (sibling, "Border")] {
        assert_eq!(&plan.authored_source[plan.controls[&node].range()], kind);
        assert!(
            plan.projected_source[plan.projected_starts[&node]..].starts_with(&format!("<{kind}"))
        );
    }
    assert!(projection.unwrap_layout(&current, &draft, wrapper).is_err());
    let mut out_of_scope = edits.clone();
    out_of_scope.push(anchor(sibling, "Canvas.Left", "7"));
    assert!(
        projection
            .unwrap_layout_with_attributes(&current, &draft, wrapper, &out_of_scope)
            .is_err()
    );
}

#[test]
fn refuses_to_hide_a_computed_trailing_anchor_when_lifting_to_canvas() {
    let source = "rsx! { Canvas { Border { TextBlock { name: \"Label\", Canvas.bottom: choose_anchor() } } } }";
    let projection = project_rust(source, 0).unwrap();
    let current = Document::new(projection.xaml()).unwrap();
    let parent = current.ast().root();
    let wrapper = current.ast().element_children(parent)[0];
    let child = current.ast().find_name("Label").unwrap();
    let mut draft = lift(&current, parent, wrapper, 0);
    assert!(projection.unwrap_layout(&current, &draft, wrapper).is_ok());
    let edits = vec![
        anchor(child, "Canvas.Left", "5"),
        anchor(child, "Canvas.Top", "9"),
    ];
    draft
        .apply("Retain Canvas positions", edits.clone())
        .unwrap();
    let error = projection
        .unwrap_layout_with_attributes(&current, &draft, wrapper, &edits)
        .err()
        .unwrap();
    assert!(error.contains("Canvas.Bottom is a Rust expression"));
}

fn anchor(node: NodeId, key: &str, value: &str) -> Edit {
    Edit::SetAttribute {
        node,
        name: key.into(),
        value: value.into(),
    }
}

fn lift(current: &Document, parent: NodeId, wrapper: NodeId, index: usize) -> Document {
    let mut draft = current.snapshot_without_history();
    let mut edits = current
        .ast()
        .element_children(wrapper)
        .into_iter()
        .enumerate()
        .map(|(offset, node)| Edit::MoveNode {
            node,
            parent,
            index: index + offset,
        })
        .collect::<Vec<_>>();
    edits.push(Edit::RemoveNode { node: wrapper });
    draft.apply("Remove wrapper", edits).unwrap();
    draft
}
