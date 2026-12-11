use super::*;
use crate::protocol::{Language, Source};
use ferroui_designer_core::TextPatch;

fn document(language: Language, source: &str) -> Source {
    Source {
        language,
        uri: "file:///CanvasText.xaml".into(),
        source: source.into(),
        caret: Default::default(),
        project: None,
    }
}

fn field(design: &DesignDocument<'_>, node: &str, property: &str) -> PropertyField {
    let ast = design.xaml.ast();
    let id = ast.find_name(node).unwrap();
    property_fields(design, ast.node(id).unwrap(), Vec::new(), |_| false)
        .into_iter()
        .find(|field| field.name == property)
        .unwrap()
}

#[test]
fn canvas_text_exposes_only_separate_authored_xaml_string_attributes() {
    let input = document(
        Language::Xaml,
        r#"<Window xmlns="https://github.com/ferroui" Name="Window" Title="Settings">
  <StackPanel>
    <TextBlock Name="Escaped" Text="{}{Binding &amp; 🧪}" />
    <TextBlock Name="Backslash" Text="{}\{literal}" />
    <TextBlock Name="LegacyEscape" Text="\{legacy}" />
    <TextBlock Name="Bound" Text="{Binding Label}" />
    <TextBlock Name="Object"><TextBlock.Text>Content</TextBlock.Text></TextBlock>
    <TextBlock Name="Default" />
    <Button Name="Empty" Content="" />
    <Button Name="Implicit">Caption</Button>
    <TabItem Name="Item" Header="Files" />
  </StackPanel>
</Window>"#,
    );
    let design = DesignDocument::parse(&input, None).unwrap();
    let canvas_text = |node, property| field(&design, node, property).canvas_text;
    assert_eq!(canvas_text("Window", "Title").as_deref(), Some("Settings"));
    assert_eq!(
        canvas_text("Escaped", "Text").as_deref(),
        Some("{Binding & 🧪}")
    );
    assert_eq!(canvas_text("Empty", "Content").as_deref(), Some(""));
    assert_eq!(
        canvas_text("Backslash", "Text").as_deref(),
        Some(r"\{literal}")
    );
    assert_eq!(canvas_text("Item", "Header").as_deref(), Some("Files"));
    for node in ["Bound", "Object", "Default", "LegacyEscape"] {
        assert_eq!(canvas_text(node, "Text"), None);
    }
    assert_eq!(canvas_text("Implicit", "Content"), None);
    let mut selection = vec![field(&design, "Escaped", "Text")];
    intersect(&mut selection, vec![field(&design, "Escaped", "Text")]);
    assert!(selection[0].canvas_text.is_none());
}

#[test]
fn canvas_text_uses_mapped_rust_strings_and_preserves_a_leading_backslash_brace() {
    let input = document(
        Language::Rust,
        r##"rsx! { StackPanel {
    TextBlock { name: "Literal", text: r#"\{Original}"# },
    TextBlock { name: "Computed", text: text_from_model() },
    Button { name: "Empty", content(""), },
} }"##,
    );
    let design = DesignDocument::parse(&input, None).unwrap();
    assert_eq!(
        field(&design, "Literal", "Text").canvas_text.as_deref(),
        Some(r"\{Original}")
    );
    assert_eq!(field(&design, "Computed", "Text").canvas_text, None);
    assert_eq!(
        field(&design, "Empty", "Content").canvas_text.as_deref(),
        Some("")
    );
    let id = design.xaml.ast().find_name("Literal").unwrap();
    let (index, _) = design.rsx_node(id).unwrap();
    let projection = design.rsx.as_ref().unwrap();
    let patches = projection
        .edit_properties(&[index], "Text", Some(r"{}\{Next} & 🧪"))
        .unwrap();
    let source = TextPatch::apply_all(&input.source, patches).unwrap();
    assert_eq!(
        source,
        input
            .source
            .replace(r##"r#"\{Original}"#"##, r#""\\{Next} & 🧪""#)
    );
    let revised = document(Language::Rust, &source);
    let design = DesignDocument::parse(&revised, None).unwrap();
    assert_eq!(
        field(&design, "Literal", "Text").canvas_text.as_deref(),
        Some(r"\{Next} & 🧪")
    );
}
