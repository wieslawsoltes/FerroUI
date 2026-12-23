use super::{panel_conversion_property, plan_panel_conversion, supports_panel_conversion};
use ferroui_designer_core::Document;

#[test]
fn replaces_native_type_and_layout_tokens_without_touching_children_or_trivia() {
    let source = concat!(
        "<Grid xmlns='https://github.com/ferroui' xmlns:p='using:FerroUI.Controls'>\r\n",
        "  <!-- Warszawa 🏙️ -->\r\n",
        "  <p:StackPanel Name='Group' p:StackPanel.Orientation = 'Vertical' Spacing='4' Width='220'>\r\n",
        "    <!-- Keep this comment -->\r\n",
        "    <Button Name='First' Content='Łódź'/>\r\n",
        "    <Border Name='Second'/>\r\n",
        "  </p:StackPanel >\r\n",
        "  <StackPanel Name='Neighbor'/>\r\n",
        "</Grid>",
    );
    let document = Document::new(source).unwrap();
    let ast = document.ast();
    let panel = ast.find_name("Group").unwrap();
    let neighbor = ast.find_name("Neighbor").unwrap();
    let children = ["First", "Second"].map(|name| ast.find_name(name).unwrap());
    let result = plan_panel_conversion(
        &document,
        panel,
        "WrapPanel",
        &[
            ("Orientation", "Horizontal".into()),
            ("ItemSpacing", "4".into()),
        ],
    )
    .unwrap();
    assert_ne!(result.panel, panel);
    assert_eq!(result.children, children);
    assert!(result.draft.ast().node(panel).is_none());
    assert_eq!(result.draft.ast().find_name("Group"), Some(result.panel));
    assert_eq!(result.draft.ast().find_name("Neighbor"), Some(neighbor));
    assert_eq!(
        result.draft.source(),
        source
            .replace("p:StackPanel", "p:WrapPanel")
            .replace(
                "p:WrapPanel.Orientation = 'Vertical'",
                "p:WrapPanel.Orientation = 'Horizontal'"
            )
            .replace("Spacing='4'", "")
            .replace("Width='220'>", "Width='220' ItemSpacing='4'>"),
    );
    assert_eq!(document.source(), source);
    assert!(
        result
            .patches
            .windows(2)
            .all(|pair| pair[0].span.end <= pair[1].span.start)
    );
    let mut applied = document.clone();
    applied
        .apply_text_patches(document.revision(), "Convert layout panel", result.patches)
        .unwrap();
    assert_eq!(applied.source(), result.draft.source());
    applied.undo().unwrap();
    assert_eq!(applied.source(), source);
}

#[test]
fn preserves_inherited_resources_styles_and_explicit_children() {
    let source = concat!(
        "<StackPanel xmlns='https://github.com/ferroui' xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml' Name='Group'>",
        "<StackPanel.Resources><SolidColorBrush x:Key='Accent' Color='#ABCDEF'/></StackPanel.Resources>",
        "<StackPanel.Styles><!-- Keep definitions --><Style Selector='Border'><Setter Property='Background' Value='{StaticResource Accent}'/></Style></StackPanel.Styles>",
        "<Panel.Children><!-- Explicit slot --><Border Name='Child'/></Panel.Children>",
        "</StackPanel>",
    );
    let document = Document::new(source).unwrap();
    let ast = document.ast();
    let panel = ast.root();
    let child = ast.find_name("Child").unwrap();
    let brush = ast
        .elements()
        .find(|node| node.local_name() == "SolidColorBrush")
        .unwrap()
        .id;
    let result = plan_panel_conversion(
        &document,
        panel,
        "FlexPanel",
        &[("Direction", "Column".into())],
    )
    .unwrap();
    assert_eq!(result.draft.ast().root(), result.panel);
    assert_eq!(result.children, [child]);
    assert!(result.draft.ast().node(brush).is_some());
    assert_eq!(
        result.draft.source(),
        source
            .replace("StackPanel", "FlexPanel")
            .replace("Name='Group'>", "Name='Group' Direction='Column'>"),
    );
}

#[test]
fn retains_shared_authored_fields_and_safe_base_property_aliases() {
    let source = "<StackPanel StackPanel.Orientation='{Binding Axis}' Spacing='6'><StackPanel.Children><Button Name='Item'/></StackPanel.Children></StackPanel>";
    let document = Document::new(source).unwrap();
    let result = plan_panel_conversion(
        &document,
        document.ast().root(),
        "ReversibleStackPanel",
        &[],
    )
    .unwrap();
    assert_eq!(
        result.draft.source(),
        source
            .replacen("<StackPanel ", "<ReversibleStackPanel ", 1)
            .replace("</StackPanel>", "</ReversibleStackPanel>"),
    );
    assert_eq!(result.children, [document.ast().find_name("Item").unwrap()]);
}

#[test]
fn protects_typed_ancestor_paths_and_relative_source_declarations() {
    for child in [
        r#"<TextBlock Text="{Binding $parent[StackPanel].Tag}"/>"#,
        r#"<TextBlock Text="{CompiledBinding Path='!$p&#97;rent[p:StackPanel; 1].IsVisible'}"/>"#,
        r#"<TextBlock Text="{ReflectionBinding Tag, RelativeSource={RelativeSource AncestorType=p:StackPanel}}"/>"#,
        r#"<TextBlock Text="{Binding Tag, RelativeSource={RelativeSource FindAncestor, AncestorType={x:Type p:StackPanel}}}"/>"#,
        r#"<TextBlock><TextBlock.Text><ReflectionBinding><ReflectionBinding.Path><![CDATA[$parent[StackPanel].Tag]]></ReflectionBinding.Path></ReflectionBinding></TextBlock.Text></TextBlock>"#,
        r#"<TextBlock><TextBlock.Text><ReflectionBinding Path="Tag"><ReflectionBinding.RelativeSource><RelativeSource AncestorType="p:StackPanel"/></ReflectionBinding.RelativeSource></ReflectionBinding></TextBlock.Text></TextBlock>"#,
        r#"<TextBlock><TextBlock.Text><ReflectionBinding Path="Tag"><ReflectionBinding.RelativeSource><RelativeSource><RelativeSource.AncestorType>p:StackPanel</RelativeSource.AncestorType></RelativeSource></ReflectionBinding.RelativeSource></ReflectionBinding></TextBlock.Text></TextBlock>"#,
        r#"<TextBlock><TextBlock.Text><ReflectionBinding Path="Tag"><ReflectionBinding.RelativeSource><RelativeSource><RelativeSource.AncestorType><x:Type TypeName="p:StackPanel"/></RelativeSource.AncestorType></RelativeSource></ReflectionBinding.RelativeSource></ReflectionBinding></TextBlock.Text></TextBlock>"#,
    ] {
        let source = format!(
            "<StackPanel xmlns:p='using:FerroUI.Controls' xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml'>{child}</StackPanel>"
        );
        let document = Document::new(&source).unwrap();
        let result = plan_panel_conversion(&document, document.ast().root(), "WrapPanel", &[]);
        assert!(
            result
                .err()
                .is_some_and(|error| error.0.contains("type-specific ancestor binding")),
            "{child}",
        );
        assert_eq!(document.source(), source);
    }
}

#[test]
fn protects_an_outer_match_when_the_replacement_would_capture_it() {
    let document = Document::new(
        r#"<WrapPanel><StackPanel Name="Convert"><TextBlock Text="{Binding $parent[WrapPanel].Tag}"/></StackPanel></WrapPanel>"#,
    ).unwrap();
    let panel = document.ast().find_name("Convert").unwrap();
    assert!(
        plan_panel_conversion(&document, panel, "WrapPanel", &[])
            .err()
            .is_some_and(|error| error.0.contains("type-specific ancestor binding")),
    );
    assert!(plan_panel_conversion(&document, panel, "FlexPanel", &[]).is_ok());
}

#[test]
fn allows_untyped_and_unaffected_ancestor_sources() {
    let source = concat!(
        "<Grid xmlns:app='urn:app'><StackPanel Name='Convert'>",
        r#"<TextBlock Text="{Binding Account.Name}"/>"#,
        r#"<TextBlock Text="{Binding $parent.Tag}"/>"#,
        r#"<TextBlock Text="{Binding $parent[2].Tag}"/>"#,
        r#"<TextBlock Text="{Binding $parent[Grid].Tag}"/>"#,
        r#"<TextBlock Text="{Binding $parent[Panel].Tag}"/>"#,
        r#"<TextBlock Text="{Binding $parent[app:StackPanel].Tag}"/>"#,
        r#"<TextBlock Text="{Binding Tag, RelativeSource={RelativeSource Self, AncestorType=StackPanel}}"/>"#,
        r#"<TextBlock Text="{Binding Tag, ConverterParameter='$parent[StackPanel].Tag'}"/>"#,
        r#"<TextBlock Text="{}{Binding $parent[WrapPanel].Tag}"/>"#,
        "</StackPanel></Grid>",
    );
    let document = Document::new(source).unwrap();
    let panel = document.ast().find_name("Convert").unwrap();
    let result = plan_panel_conversion(&document, panel, "WrapPanel", &[]).unwrap();
    assert_eq!(
        result.draft.source(),
        source
            .replace("<StackPanel Name", "<WrapPanel Name")
            .replace("</StackPanel>", "</WrapPanel>"),
    );
}

#[test]
fn compares_native_stack_assignability_in_both_directions() {
    for (current, target, type_name, allowed) in [
        ("StackPanel", "ReversibleStackPanel", "StackPanel", true),
        ("ReversibleStackPanel", "StackPanel", "StackPanel", true),
        ("ReversibleStackPanel", "WrapPanel", "StackPanel", false),
        (
            "StackPanel",
            "ReversibleStackPanel",
            "ReversibleStackPanel",
            false,
        ),
    ] {
        let source = format!(
            r#"<{current}><TextBlock Text="{{Binding $parent[{type_name}].Tag}}"/></{current}>"#,
        );
        let document = Document::new(&source).unwrap();
        assert_eq!(
            plan_panel_conversion(&document, document.ast().root(), target, &[]).is_ok(),
            allowed,
            "{current} → {target}: {type_name}",
        );
    }
}

#[test]
fn rejects_protected_expressions_object_values_and_ambiguous_source() {
    for (source, target, values, reason) in [
        (
            "<StackPanel Spacing='{Binding Gap}'/>",
            "WrapPanel",
            vec![],
            "Spacing is an expression",
        ),
        (
            "<StackPanel Orientation='{Binding Axis}'/>",
            "WrapPanel",
            vec![("Orientation", "Horizontal".into())],
            "Orientation is an expression",
        ),
        (
            "<StackPanel><StackPanel.Spacing><Binding Path='Gap'/></StackPanel.Spacing></StackPanel>",
            "WrapPanel",
            vec![],
            "property element",
        ),
        (
            "<StackPanel Orientation='Vertical' StackPanel.Orientation='Horizontal'/>",
            "WrapPanel",
            vec![],
            "multiple authored declarations",
        ),
        (
            "<StackPanel ItemSpacing='{Binding Gap}'/>",
            "WrapPanel",
            vec![("ItemSpacing", "8".into())],
            "ItemSpacing has no authored source property",
        ),
        (
            "<StackPanel xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml' x:Class='Views.Root'/>",
            "WrapPanel",
            vec![],
            "class-specific XAML directive",
        ),
        (
            "<StackPanel><StackPanel.Children><Button/></StackPanel.Children><Border/></StackPanel>",
            "WrapPanel",
            vec![],
            "mixes implicit and explicit children",
        ),
    ] {
        let document = Document::new(source).unwrap();
        let result = plan_panel_conversion(&document, document.ast().root(), target, &values);
        assert!(
            result.err().is_some_and(|error| error.0.contains(reason)),
            "{source}"
        );
        assert_eq!(document.source(), source);
    }
}

#[test]
fn rejects_authoring_flex_placement_on_either_side_of_a_conversion() {
    for (source, destination) in [
        (
            "<StackPanel xmlns:p='using:FerroUI.Controls'><Button p:Flex.Grow='1'/></StackPanel>",
            "FlexPanel",
        ),
        (
            "<FlexPanel><FlexPanel.Children><Border><Flex.Order>1</Flex.Order></Border></FlexPanel.Children></FlexPanel>",
            "StackPanel",
        ),
    ] {
        let document = Document::new(source).unwrap();
        let result = plan_panel_conversion(&document, document.ast().root(), destination, &[]);
        assert!(
            result
                .err()
                .is_some_and(|error| error.0.contains("Resolve Flex item placement"))
        );
    }
    let custom = "<StackPanel xmlns:p='urn:app'><Button p:Flex.Order='1'/></StackPanel>";
    let document = Document::new(custom).unwrap();
    let result = plan_panel_conversion(&document, document.ast().root(), "FlexPanel", &[]).unwrap();
    assert!(result.draft.source().contains("p:Flex.Order='1'"));
}

#[test]
fn requires_supported_classes_and_unique_literal_target_layout_fields() {
    assert!(supports_panel_conversion("FlexPanel"));
    assert!(!supports_panel_conversion("Grid"));
    assert!(panel_conversion_property(
        "ReversibleStackPanel",
        "ReverseOrder"
    ));
    assert!(panel_conversion_property(
        "ReversibleStackPanel",
        "AreHorizontalSnapPointsRegular"
    ));
    assert!(!panel_conversion_property("FlexPanel", "Width"));
    let document = Document::new("<StackPanel/>").unwrap();
    let panel = document.ast().root();
    for (target, values) in [
        ("Grid", vec![]),
        ("StackPanel", vec![]),
        ("WrapPanel", vec![("Width", "30".into())]),
        ("WrapPanel", vec![("ItemSpacing", "{Binding Gap}".into())]),
        (
            "WrapPanel",
            vec![("ItemSpacing", "6".into()), ("ItemSpacing", "8".into())],
        ),
    ] {
        assert!(plan_panel_conversion(&document, panel, target, &values).is_err());
    }
    let result = plan_panel_conversion(&document, panel, "WrapPanel", &[]).unwrap();
    assert_eq!(result.draft.source(), "<WrapPanel/>");
}
