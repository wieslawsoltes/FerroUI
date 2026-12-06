use super::State;
use crate::tree::Element;
use crate::{image_source, literal::Literal};
use ferroui_designer_core::SourceSpan;
use std::collections::BTreeSet;
use syn::{spanned::Spanned, Expr};

pub(super) struct PropertyField<'a> {
    pub field: Option<SourceSpan>,
    pub fallback: SourceSpan,
    pub expression: Option<&'a Expr>,
}

impl State<'_> {
    pub(super) fn project_property(
        &mut self,
        index: usize,
        result: &mut Element,
        seen: &mut BTreeSet<String>,
        key: String,
        text: &str,
        source: PropertyField<'_>,
    ) {
        let operand = source.expression.map_or(source.fallback, |value| {
            let range = value.span().byte_range();
            SourceSpan::new(range.start, range.end)
        });
        let node = &mut self.nodes[index];
        let omitted = if !seen.insert(key.clone()) {
            result.properties.remove(&key);
            node.properties.remove(&key);
            node.fields.remove(&key);
            format!("Repeated {}.{key}", node.class)
        } else if let Some((field, text)) =
            source.field.zip(node.class.literal(&key).and_then(|kind| {
                let expression = source.expression?;
                match kind {
                    Literal::EmbeddedImage => image_source::projected_reference(
                        expression,
                        text,
                        self.modules,
                        &self.image_includes,
                        |function| {
                            self.local_rust
                                .get_or_insert_with(|| {
                                    crate::local_rust::LocalRust::parse(
                                        text,
                                        operand.start,
                                        self.modules,
                                    )
                                })
                                .path(function)
                        },
                    )
                    .map(|reference| {
                        self.preserve_asset_expressions |= reference.preserve_expression;
                        reference.uri
                    }),
                    _ => kind.read_rust(expression),
                }
            }))
        {
            node.properties.insert(key.clone(), operand);
            node.fields.insert(key.clone(), field);
            result.properties.insert(key, text);
            return;
        } else {
            format!("{}.{key} expression", node.class)
        };
        node.expressions.insert(key, operand);
        self.omit(omitted);
    }
}

#[cfg(test)]
mod tests {
    use crate::{analyze_rsx, project_rust};
    use ferroui_designer_core::TextPatch;

    #[test]
    fn wrap_literals_use_the_native_choices_and_automatic_dimension_codec() {
        use ferroui_designer_core::{Document, Edit};

        let source = r#"fn view() -> Element {
    rsx! { WrapPanel {
        name: "Tiles",
        items_alignment: WrapPanelItemsAlignment::Center,
        items_stretch: WrapPanelItemsStretch::Last,
        item_width: /* retain */ 96.0,
        item_height: ::core::primitive::f64::NAN,
        line_spacing: gap(),
        Border {}
    }}
}"#;
        let projection = project_rust(source, source.find("rsx!").unwrap()).unwrap();
        let markup = projection.xaml();
        assert!(markup.contains("ItemsAlignment=\"Center\""));
        assert!(markup.contains("ItemsStretch=\"Last\""));
        assert!(markup.contains("ItemHeight=\"NaN\""));
        let wrap = &projection.nodes[0];
        assert!(wrap.supports_automatic_dimension("ItemWidth"));
        assert!(wrap.supports_automatic_dimension("ItemHeight"));
        assert!(!wrap.supports_automatic_dimension("ItemSpacing"));
        assert!(wrap.expressions.contains_key("LineSpacing"));

        let current = Document::new(markup).unwrap();
        let target = current.ast().find_name("Tiles").unwrap();
        let edits = vec![
            Edit::SetAttribute { node: target, name: "ItemWidth".into(), value: "NaN".into() },
            Edit::SetAttribute { node: target, name: "ItemsAlignment".into(), value: "StretchAll".into() },
        ];
        let mut candidate = current.snapshot_without_history();
        candidate.apply("Wrap layout", edits.clone()).unwrap();
        let plan = projection.plan_child_edit(&current, &candidate, &edits, None).unwrap();
        assert!(plan.authored_source.contains("item_width: /* retain */ ::core::primitive::f64::NAN"));
        assert!(plan.authored_source.contains("items_alignment: ::ferroui_controls::WrapPanelItemsAlignment::StretchAll"));
        assert!(plan.authored_source.contains("line_spacing: gap()"));
    }

    #[test]
    fn native_flow_literals_round_trip_with_child_overrides_and_opaque_values() {
        let source = r#"fn view() -> Element {
    rsx! { ReversibleStackPanel { reverse_order: true,
        FlexPanel { direction: FlexDirection::RowReverse, row_spacing: compute_gap(),
            Border { name: "Card", Flex.align_self: /* keep */ Some(FlexAlignItems::FlexStart), flex_grow: 2.0 }
        }
    }}
}"#;
        let projection = project_rust(source, source.find("rsx!").unwrap()).unwrap();
        let markup = projection.xaml();
        assert!(markup.contains("ReverseOrder=\"true\""));
        assert!(markup.contains("Direction=\"RowReverse\""));
        assert!(markup.contains("Flex.AlignSelf=\"FlexStart\""));
        assert!(markup.contains("Flex.Grow=\"2\""));
        assert!(projection.nodes[1].expressions.contains_key("RowSpacing"));
        let current = ferroui_designer_core::Document::new(markup).unwrap();
        let edit = ferroui_designer_core::Edit::SetAttribute {
            node: current.ast().find_name("Card").unwrap(),
            name: "Flex.AlignSelf".into(),
            value: "Center".into(),
        };
        let mut candidate = current.snapshot_without_history();
        candidate.apply("Align Flex item", vec![edit.clone()]).unwrap();
        let plan = projection.plan_child_edit(&current, &candidate, &[edit], None).unwrap();
        let rewritten = plan.authored_source;
        assert!(rewritten.contains("/* keep */ ::core::option::Option::Some(::ferroui_controls::FlexAlignItems::Center)"));
        assert!(rewritten.contains("row_spacing: compute_gap()"));
        let next = project_rust(&rewritten, rewritten.find("rsx!").unwrap()).unwrap();
        assert!(next.xaml().contains("Flex.AlignSelf=\"Center\""));
        let reset = next.edit_property(2, "Flex.AlignSelf", None).unwrap();
        let reset = TextPatch::apply_all(&rewritten, vec![reset]).unwrap();
        assert!(reset.contains("/* keep */"));
        assert!(reset.contains("flex_grow: 2.0"));
        let next = project_rust(&reset, reset.find("rsx!").unwrap()).unwrap();
        assert!(!next.xaml().contains("Flex.AlignSelf"));
    }

    #[test]
    fn property_reset_keeps_comments_before_within_and_after_a_builder_call() {
        let source = concat!(
            "rsx! { Button {\r\n",
            "    // preferred width\r\n",
            "    width(/* minimum 🧪 */ 112.0,) /* logical */,\r\n",
            "    content(\"Next\"),\r\n",
            "} }",
        );
        let projection = project_rust(source, 0).unwrap();
        let patch = projection.edit_property(0, "Width", None).unwrap();
        let edited = TextPatch::apply_all(source, vec![patch]).unwrap();
        for trivia in ["// preferred width", "/* minimum 🧪 */", "/* logical */"] {
            assert!(edited.contains(trivia));
        }
        assert!(!edited.contains("width("));
        assert!(edited.contains("content(\"Next\"),\r\n"));
        let result = project_rust(&edited, 0).unwrap();
        assert_eq!(result.omitted_count, 0);
        assert!(!result.nodes[0].properties.contains_key("Width"));
    }

    #[test]
    fn only_layout_dimensions_accept_the_explicit_automatic_sentinel() {
        let source = r#"rsx! { Border { width(/* keep width */ 140.0), height: preferred_height(), opacity: ::core::primitive::f64::NAN } }"#;
        let projection = project_rust(source, 0).unwrap();
        assert!(projection.nodes[0].supports_automatic_dimension("Width"));
        assert!(!projection.nodes[0].supports_automatic_dimension("Opacity"));
        let patches = projection.edit_properties(&[0], "Width", Some("NaN")).unwrap();
        let edited = TextPatch::apply_all(source, patches).unwrap();
        assert_eq!(edited, source.replace("140.0", "::core::primitive::f64::NAN"));
        let projection = project_rust(&edited, 0).unwrap();
        assert!(projection.xaml().contains("Width=\"NaN\""));
        assert!(projection.nodes[0].properties.contains_key("Width"));
        for property in ["Height", "Opacity"] {
            assert!(projection.nodes[0].expressions.contains_key(property));
            assert!(projection.edit_properties(&[0], property, Some("120")).is_err());
        }
    }

    #[test]
    fn an_ambiguous_or_nonliteral_builder_call_cannot_be_reset_or_overwritten() {
        for field in [
            "width(ideal_width())",
            "width()",
            "width(12.0, 24.0)",
            "width(12.0), width: 18.0",
            "width: 12.0, width(18.0)",
        ] {
            let source = format!("rsx! {{ Button {{ {field} }} }}");
            let projection = project_rust(&source, 0).unwrap();
            assert!(!projection.nodes[0].properties.contains_key("Width"));
            assert!(projection.nodes[0].expressions.contains_key("Width"));
            assert!(projection.edit_property(0, "Width", None).is_err());
            assert!(projection.edit_property(0, "Width", Some("23")).is_err());
            let analysis = serde_json::to_value(analyze_rsx(&source)).unwrap();
            assert!(analysis["nodes"][0]["fields"]
                .as_array()
                .unwrap()
                .iter()
                .all(|field| field["literal"] == false));
        }
    }

    #[test]
    fn image_source_call_updates_only_the_original_include() {
        let source = r##"rsx! { Image {
            source(::ferroui_view::embedded_image(
                /* license 🎨 */ ::core::include_bytes!(r#"../art/Łódź #%.png"#),
            )),
        } }"##
            .replace('\n', "\r\n");
        let projection = project_rust(&source, 0).unwrap();
        assert!(projection.nodes[0].can_set_image_source());
        assert!(projection
            .xaml()
            .contains("../art/%C5%81%C3%B3d%C5%BA%20%23%25.png"));
        let patch = projection
            .edit_property(0, "Source", Some("../art/Next%20image.png"))
            .unwrap();
        assert_eq!(
            TextPatch::apply_all(&source, vec![patch]).unwrap(),
            source.replace("Łódź #%.png", "Next image.png"),
        );
    }

    #[test]
    fn attached_layout_call_preserves_spelling_and_shares_its_xaml_property() {
        let source = r#"rsx! { Grid { Button { grid_row(/* lane */ 1), content("Next") } } }"#;
        let projection = project_rust(source, 0).unwrap();
        assert_eq!(projection.omitted_count, 0);
        let draft = projection
            .xaml()
            .replace("Grid.Row=\"1\"", "Grid.Row=\"2\"");
        assert_eq!(
            TextPatch::apply_all(source, projection.apply_xaml(&draft).unwrap()).unwrap(),
            source.replace("/* lane */ 1", "/* lane */ 2"),
        );
        for previous in ["Grid.row: 0", "grid_row: 0"] {
            let duplicate = source.replace("grid_row(", &format!("{previous}, grid_row("));
            let projection = project_rust(&duplicate, 0).unwrap();
            assert!(projection.nodes[1].expressions.contains_key("Grid.Row"));
            assert!(projection.edit_property(1, "Grid.Row", Some("2")).is_err());
        }
    }
}
