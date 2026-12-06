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
