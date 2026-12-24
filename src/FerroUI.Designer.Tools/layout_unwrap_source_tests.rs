use super::*;

#[test]
fn lifts_unnamed_children_with_disjoint_crlf_splices_and_retained_ids() {
    let source = concat!(
        "<Grid xmlns='https://github.com/ferroui' xmlns:l='using:FerroUI.Layout'>\r\n",
        "  <!-- untouched 🦀 -->\r\n",
        "  <Border Name='before'/>\r\n",
        "  <StackPanel l:Layoutable.Width='120' Orientation='Vertical'>\r\n",
        "    <!-- keep 🎉 -->\r\n",
        "    <Border><TextBlock Text='κόσμε &amp; é'/></Border>\r\n",
        "    <Border/>\r\n",
        "  </StackPanel>\r\n",
        "  <Border Name='after'/>\r\n",
        "</Grid>",
    );
    let mut document = Document::new(source).unwrap();
    let root = document.ast().root();
    let siblings = document.ast().element_children(root);
    let wrapper = siblings[1];
    let children = document.ast().element_children(wrapper);
    let text_block = document.ast().element_children(children[0])[0];
    let draft = plan_selection_unwrap(&document, wrapper).unwrap();
    assert_eq!(draft.wrapper, wrapper);
    assert_eq!(draft.parent, root);
    assert_eq!(draft.container, root);
    assert_eq!(draft.children, children);
    assert_eq!(draft.xaml_patches().len(), 2);
    assert!(
        draft
            .xaml_patches()
            .windows(2)
            .all(|pair| pair[0].span.end <= pair[1].span.start)
    );
    let expected = source
        .replace(
            "  <StackPanel l:Layoutable.Width='120' Orientation='Vertical'>\r\n",
            "",
        )
        .replace("  </StackPanel>\r\n", "");
    assert_eq!(
        TextPatch::apply_all(source, draft.xaml_patches().to_vec()).unwrap(),
        expected
    );
    let revision = document.revision();
    document
        .apply_text_patches(
            revision,
            "Remove layout wrapper",
            draft.xaml_patches().to_vec(),
        )
        .unwrap();
    assert_eq!(document.source(), expected);
    assert_eq!(
        document.ast().element_children(root),
        [siblings[0], children[0], children[1], siblings[2]]
    );
    assert!(document.ast().node(wrapper).is_none());
    let nested = document.ast().node(text_block).unwrap();
    assert_eq!(nested.parent, Some(children[0]));
    let unicode_range = nested.attribute_info("Text").unwrap().value_span.range();
    assert_eq!(&document.source()[unicode_range], "κόσμε &amp; é");
    document.undo().unwrap();
    assert_eq!(document.source(), source);
    assert_eq!(document.ast().element_children(wrapper), children);
}

#[test]
fn removes_only_compatible_explicit_wrapper_slot_tags() {
    let source = concat!(
        "<Grid><Grid.Children><Button/><Border Padding='4'>",
        "<Decorator.Child><!-- label --><TextBlock Name='keep'/>",
        "</Decorator.Child></Border><Button/></Grid.Children></Grid>",
    );
    let mut document = Document::new(source).unwrap();
    let root = document.ast().root();
    let fixture = document.ast().element_children(root)[0];
    let wrapper = document.ast().element_children(fixture)[1];
    let child = document.ast().find_name("keep").unwrap();
    let plan = plan_selection_unwrap(&document, wrapper).unwrap();
    assert_eq!(plan.parent, root);
    assert_eq!(plan.container, fixture);
    assert_eq!(plan.children, [child]);
    assert_eq!(plan.xaml_patches().len(), 4);
    let revision = document.revision();
    document
        .apply_text_patches(
            revision,
            "Remove layout wrapper",
            plan.xaml_patches().to_vec(),
        )
        .unwrap();
    assert_eq!(
        document.source(),
        "<Grid><Grid.Children><Button/><!-- label --><TextBlock Name='keep'/><Button/></Grid.Children></Grid>"
    );
    assert_eq!(document.ast().node(child).unwrap().parent, Some(fixture));
}

#[test]
fn rejects_scopes_semantics_and_ambiguous_content() {
    for (wrapper, reason) in [
        (
            "<StackPanel Name='Named'><Button/></StackPanel>",
            "owns Name",
        ),
        (
            "<StackPanel DataContext='{Binding}'><Button/></StackPanel>",
            "owns DataContext",
        ),
        (
            "<StackPanel Width=' {Binding Size}'><Button/></StackPanel>",
            "is an expression",
        ),
        (
            "<StackPanel ClipToBounds='True'><Button/></StackPanel>",
            "owns ClipToBounds",
        ),
        (
            "<StackPanel xmlns='https://github.com/ferroui'><Button/></StackPanel>",
            "namespace scope",
        ),
        (
            "<StackPanel local:Canvas.Left='1'><Button/></StackPanel>",
            "local:Canvas.Left",
        ),
        (
            "<StackPanel><StackPanel.Resources/><Button/></StackPanel>",
            "property elements",
        ),
        (
            "<StackPanel><StackPanel.Children xmlns:local='urn:inner'><Button/></StackPanel.Children></StackPanel>",
            "attributes or namespace",
        ),
        (
            "<StackPanel><DockPanel.Children><Button/></DockPanel.Children></StackPanel>",
            "explicit authored content slot",
        ),
        (
            "<StackPanel><StackPanel.Children><Button/></StackPanel.Children><Button/></StackPanel>",
            "explicit authored content slot",
        ),
        (
            "<StackPanel>Keep this text<Button/></StackPanel>",
            "authored text",
        ),
    ] {
        let doc =
            Document::new(format!("<Grid xmlns:local='urn:project'>{wrapper}</Grid>")).unwrap();
        let id = doc.ast().element_children(doc.ast().root())[0];
        let error = plan_selection_unwrap(&doc, id).unwrap_err();
        assert!(
            error.0.contains(reason),
            "{} did not report {reason}",
            error.0
        );
    }
    let doc =
        Document::new("<Border><StackPanel><Button/><Button/></StackPanel></Border>").unwrap();
    let id = doc.ast().element_children(doc.ast().root())[0];
    assert!(
        plan_selection_unwrap(&doc, id)
            .unwrap_err()
            .0
            .contains("only one child")
    );
    let doc = Document::new("<StackPanel><Button/></StackPanel>").unwrap();
    let id = doc.ast().root();
    assert!(
        plan_selection_unwrap(&doc, id)
            .unwrap_err()
            .0
            .contains("document root")
    );
}

#[test]
fn rejects_ancestor_sources_in_promoted_subtrees() {
    for child in [
        r#"<TextBlock Text="{Binding $parent.Name}"/>"#,
        r#"<Border><TextBlock Text="{CompiledBinding Path='!$p&#97;rent[StackPanel;1].IsVisible'}"/></Border>"#,
        r#"<TextBlock Text="{m:ReflectionBindingExtension Name, RelativeSource={m:RelativeSourceExtension AncestorType=StackPanel}}"/>"#,
        r#"<TextBlock Text="{Binding Name, RelativeSource={RelativeSource FindAncestor, AncestorType=StackPanel}}"/>"#,
        r#"<TextBlock.Text><ReflectionBinding Path="$parent.Tag"/></TextBlock.Text>"#,
        r#"<TextBlock.Text><ReflectionBinding><ReflectionBinding.Path><![CDATA[$parent.Tag]]></ReflectionBinding.Path></ReflectionBinding></TextBlock.Text>"#,
        r#"<TextBlock.Text><ReflectionBinding Path="Name"><ReflectionBinding.RelativeSource><RelativeSource Mode="FindAncestor"/></ReflectionBinding.RelativeSource></ReflectionBinding></TextBlock.Text>"#,
        r#"<TextBlock.Text><ReflectionBinding Path="Name"><ReflectionBinding.RelativeSource><RelativeSource><RelativeSource.Mode>FindAncestor</RelativeSource.Mode></RelativeSource></ReflectionBinding.RelativeSource></ReflectionBinding></TextBlock.Text>"#,
    ] {
        let child = if child.starts_with("<TextBlock.Text>") {
            format!("<TextBlock>{child}</TextBlock>")
        } else {
            child.to_owned()
        };
        let source = format!(
            "<Grid xmlns:m='using:FerroUI.Markup.Xaml.MarkupExtensions'><StackPanel>{child}</StackPanel></Grid>"
        );
        let document = Document::new(&source).unwrap();
        let wrapper = document.ast().element_children(document.ast().root())[0];
        let error = plan_selection_unwrap(&document, wrapper).unwrap_err();
        assert!(error.0.contains("ancestor binding"), "{child}: {error}");
        assert_eq!(document.source(), source);
    }
}

#[test]
fn preserves_bindings_and_literals_that_do_not_follow_ancestors() {
    let children = concat!(
        r#"<TextBlock Text="{Binding Account.Name}"/>"#,
        r#"<TextBlock Text="{Binding $self.Name}"/>"#,
        r#"<TextBlock Text="{Binding Name, RelativeSource={RelativeSource Self}}"/>"#,
        r#"<TextBlock Text="{Binding Name, RelativeSource={RelativeSource Mode=TemplatedParent}}"/>"#,
        r#"<TextBlock Text="{Binding Name, RelativeSource={RelativeSource Mode=DataContext}}"/>"#,
        r#"<TextBlock Text="{}{Binding $parent.Name}"/>"#,
        r#"<TextBlock Text="{Binding Value, ConverterParameter='$parent.Name'}"/>"#,
        r#"<TextBlock Text="{local:Binding $parent.Name}"/>"#,
        r#"<TextBlock><TextBlock.Text><ReflectionBinding Path="Name"><ReflectionBinding.RelativeSource><RelativeSource><RelativeSource.Mode>Self</RelativeSource.Mode></RelativeSource></ReflectionBinding.RelativeSource></ReflectionBinding></TextBlock.Text></TextBlock>"#,
    );
    let before = format!("<Grid xmlns:local='urn:app'><StackPanel>{children}</StackPanel></Grid>");
    let document = Document::new(&before).unwrap();
    let wrapper = document.ast().element_children(document.ast().root())[0];
    let plan = plan_selection_unwrap(&document, wrapper).unwrap();
    assert_eq!(
        TextPatch::apply_all(&before, plan.xaml_patches().to_vec()).unwrap(),
        format!("<Grid xmlns:local='urn:app'>{children}</Grid>")
    );
}
