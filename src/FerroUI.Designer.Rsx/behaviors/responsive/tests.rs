use crate::project_rust;
use ferroui_designer_animation::BehaviorAction;
use ferroui_designer_core::{Document, Edit, TextPatch};
use ferroui_designer_tools::breakpoints::{breakpoints, BreakpointKind};

const SOURCE: &str = r#"
use ferroui_view::behavior::{adaptive, adaptive_class, aspect_ratio, aspect_ratio_class, breakpoint_range, Comparison};
fn view() -> Element {
    rsx! { Canvas {
        Border { name: "Card", behaviors: [
            adaptive(None, None, [
                adaptive_class("compact", false, None,
                    breakpoint_range(Option::Some(/* keep 🍃 */
                        520.0_f64, /* preserve tail */), Comparison::GreaterThanOrEqual, None, Comparison::LessThan),
                    breakpoint_range(None, Comparison::GreaterThanOrEqual, None, Comparison::LessThan)),
            ]),
            aspect_ratio(None, None, [
                aspect_ratio_class("landscape", false, None,
                    breakpoint_range(Some(1.0), Comparison::GreaterThanOrEqual, Some(f64::INFINITY), Comparison::LessThan)),
            ]),
        ] }
    }}
}
"#;

#[test]
fn responsive_rust_rules_map_to_native_xaml_and_patch_exact_operands() {
    let source = SOURCE.replace('\n', "\r\n");
    let caret = source.find("rsx!").unwrap();
    let projection = project_rust(&source, caret).unwrap();
    let document = Document::new(projection.preview_markup().source).unwrap();
    let rules = breakpoints(&document);
    assert_eq!(rules.len(), 2);
    let adaptive = &rules[0];
    assert_eq!(adaptive.kind, BreakpointKind::AdaptiveClass);
    assert_eq!(rules[1].kind, BreakpointKind::AspectRatioClass);
    assert_eq!(adaptive.owner, document.ast().find_name("Card").unwrap());
    let offset = document.ast().node(adaptive.node).unwrap().span.start;
    let span = projection.breakpoint_source(offset).unwrap();
    assert!(source[span.range()].starts_with("adaptive_class"));
    let patches = projection
        .plan_breakpoint_edit(&document, adaptive.node, "MinWidth", Some("640"))
        .unwrap();
    assert_eq!(patches.len(), 1);
    assert_eq!(&source[patches[0].span.range()], "520.0_f64");
    let edited = TextPatch::apply_all(&source, patches).unwrap();
    assert_eq!(edited, source.replace("520.0_f64", "640.0_f64"));
    let behavior = (0..projection.nodes.len())
        .find_map(|owner| projection.behaviors(owner).first())
        .unwrap();
    let mut model = behavior.model().clone();
    let BehaviorAction::Custom { properties, .. } = &mut model.actions[0] else {
        panic!("Expected an adaptive class action");
    };
    properties.insert("MinWidth".into(), "640".into());
    let model_patches = behavior.patch_model(&source, &model).unwrap();
    assert_eq!(
        TextPatch::apply_all(&source, model_patches).unwrap(),
        edited
    );

    let next = project_rust(&edited, caret).unwrap();
    let document = Document::new(next.preview_markup().source).unwrap();
    let rules = breakpoints(&document);
    let patches = next
        .plan_breakpoint_edit(&document, rules[1].node, "MaxRatio", Some("2"))
        .unwrap();
    assert_eq!(
        TextPatch::apply_all(&edited, patches).unwrap(),
        edited.replace("Some(f64::INFINITY)", "Some(2.0)")
    );
    let patches = next
        .plan_breakpoint_edit(&document, rules[1].node, "MaxRatio", None)
        .unwrap();
    let reset = TextPatch::apply_all(&edited, patches).unwrap();
    assert!(!reset.contains("Some(f64::INFINITY)"));
    assert!(reset.contains("/* keep 🍃 */"));
    let next = project_rust(&reset, caret).unwrap();
    let document = Document::new(next.preview_markup().source).unwrap();
    let rules = breakpoints(&document);
    let patches = next
        .plan_breakpoint_edit(&document, rules[0].node, "IsPseudoClass", Some("True"))
        .unwrap();
    let pseudo = TextPatch::apply_all(&reset, patches).unwrap();
    assert!(pseudo.contains("adaptive_class(\":compact\", true"));
    assert!(next
        .plan_breakpoint_edit(&document, rules[0].node, "ClassName", None)
        .is_err());
}

#[test]
fn computed_responsive_rule_keeps_the_rest_of_the_preview() {
    let source = SOURCE.replace("520.0_f64", "read_width()");
    let projection = project_rust(&source, source.find("rsx!").unwrap()).unwrap();
    let document = Document::new(projection.preview_markup().source).unwrap();
    let rules = breakpoints(&document);
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0].kind, BreakpointKind::AspectRatioClass);
    assert!(projection.omitted_count > 0);
    assert!(document.ast().find_name("Card").is_some());
}

#[test]
fn ordinary_layout_edits_keep_responsive_projection() {
    let caret = SOURCE.find("rsx!").unwrap();
    let projection = project_rust(SOURCE, caret).unwrap();
    let document = Document::new(projection.preview_markup().source).unwrap();
    let card = document.ast().find_name("Card").unwrap();
    let edits = vec![Edit::SetAttribute {
        node: card,
        name: "Width".into(),
        value: "420".into(),
    }];
    let mut candidate = document.snapshot_without_history();
    candidate.apply("Set width", edits.clone()).unwrap();
    let updated = projection
        .plan_child_edit(&document, &candidate, &edits, None)
        .unwrap();
    assert!(updated.authored_source.contains("width: 420.0"));
    assert!(updated.authored_source.contains(
        "Option::Some(/* keep 🍃 */\n                        520.0_f64, /* preserve tail */)"
    ));
    assert_eq!(
        breakpoints(&Document::new(updated.projected_source).unwrap()).len(),
        2
    );
}
