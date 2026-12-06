use super::*;

struct NoIncludes;

impl ComponentResourceSources for NoIncludes {
    fn include(&self, _: &str, _: &Document, _: &Node) -> Option<IncludedResourceDocument<'_>> {
        None
    }
}

const SOURCES: ResourceCopySources<'_> = ResourceCopySources {
    address: "View.xaml",
    graph: &NoIncludes,
    includes: &[],
};

const VIEW: &str = r##"<fu:Grid xmlns:fu="https://github.com/ferroui" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml">
  <fu:Grid.Resources>
    <fu:SolidColorBrush x:Key="Ink" Color="#112233"/>
  </fu:Grid.Resources>
  <fu:Button x:Name="Primary">
    <fu:Button.Template>
      <!-- Keep the launch template explanation here. 🍃 -->
      <fu:ControlTemplate TargetType="fu:Button">
        <fu:StackPanel Background="{fu:StaticResource Ink}">
          <fu:TextBlock x:Name="Title" Text="{fu:TemplateBinding Content}"/>
          <fu:TextBlock Text="{fu:Binding #Title.Text}"/>
          <fu:Image Source="Assets/Logo.png"/>
        </fu:StackPanel>
      </fu:ControlTemplate>
      <!-- Keep the slot note too. -->
    </fu:Button.Template>
  </fu:Button>
  <fu:Button x:Name="Peer" Background="{fu:StaticResource Ink}"/>
</fu:Grid>
"##;

fn slot(document: &Document) -> ItemTemplateSlot {
    let node = document.ast().find_name("Primary").unwrap();
    let member = document
        .ast()
        .element_children(node)
        .into_iter()
        .find(|&child| {
            document
                .ast()
                .node(child)
                .is_some_and(|node| node.local_name() == "Button.Template")
        })
        .unwrap();
    ItemTemplateSlot::read(
        document,
        node,
        ItemTemplateMember::Template,
        ItemTemplateDeclaration::Element(member),
        None,
    )
    .unwrap()
}

#[test]
fn extract_inline_template_preserves_its_wrapper_bindings_resources_and_crlf() {
    let original = VIEW.replace('\n', "\r\n");
    let mut document = Document::new(&original).unwrap();
    let template = slot(&document);
    let owner = document.ast().root();
    let peer = document.ast().find_name("Peer").unwrap();
    let ink = resolve_component_resource(&document, peer, "Ink").unwrap();
    let key = "Launch & review";
    let patches = template
        .plan_resource_extraction(&document, &SOURCES, owner, key)
        .unwrap();
    assert_eq!(patches.len(), 2);
    document
        .apply_text_patches(document.revision(), "Extract template resource", patches)
        .unwrap();
    assert!(
        matches!(slot(&document).value, ItemTemplateValue::Resource {
        key: actual, dynamic: false, definition: Some(_)
    } if actual == key)
    );
    assert_eq!(
        resolve_component_resource(&document, peer, "Ink"),
        Some(ink)
    );
    assert!(document.source().contains("<fu:Button.Template>\r\n      <!-- Keep the launch template explanation here. 🍃 -->\r\n      <fu:StaticResource ResourceKey=\"Launch &amp; review\" />\r\n      <!-- Keep the slot note too. -->\r\n    </fu:Button.Template>"));
    assert!(document
        .source()
        .contains("Text=\"{fu:TemplateBinding Content}\""));
    assert!(document
        .source()
        .contains("Text=\"{fu:Binding #Title.Text}\""));
    assert!(document.source().contains("Source=\"Assets/Logo.png\""));
    assert!(!document.source().replace("\r\n", "").contains('\n'));
    document.undo().unwrap();
    assert_eq!(document.source(), original);
}

#[test]
fn extract_inline_template_rejects_rebinding_existing_uses_or_changing_scope() {
    let document = Document::new(VIEW.replace(
        "<fu:Button x:Name=\"Primary\">",
        r#"<fu:Button x:Name="Primary">
    <fu:Button.Resources><fu:SolidColorBrush x:Key="Ink" Color="Orange"/></fu:Button.Resources>"#,
    ))
    .unwrap();
    let template = slot(&document);
    assert!(template
        .plan_resource_extraction(&document, &SOURCES, document.ast().root(), "Launch")
        .unwrap_err()
        .to_string()
        .contains("change the resource 'Ink'"));
    assert!(template
        .plan_resource_extraction(&document, &SOURCES, template.owner, "Launch")
        .is_ok());

    let document = Document::new(VIEW.replace(
        "{fu:StaticResource Ink}\"/>",
        "{fu:StaticResource Future}\"/>",
    ))
    .unwrap();
    let template = slot(&document);
    assert!(template
        .plan_resource_extraction(&document, &SOURCES, document.ast().root(), "Future")
        .unwrap_err()
        .to_string()
        .contains("unused"));

    let document = Document::new(VIEW.replace(
        "x:Name=\"Primary\"",
        "x:Name=\"Primary\" xml:base=\"Customer/\"",
    ))
    .unwrap();
    assert!(slot(&document)
        .plan_resource_extraction(&document, &SOURCES, document.ast().root(), "Launch")
        .unwrap_err()
        .to_string()
        .contains("relative asset base"));

    let document = Document::new(VIEW.replace("#Title.Text", "#Peer.Content")).unwrap();
    assert!(slot(&document)
        .plan_resource_extraction(&document, &SOURCES, document.ast().root(), "Launch")
        .unwrap_err()
        .to_string()
        .contains("outside its own unambiguous scope"));
}

#[test]
fn extract_inline_template_creates_a_local_dictionary_for_a_data_template() {
    let original = r#"<ListBox xmlns="https://github.com/ferroui" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml">
  <ListBox.ItemTemplate>
    <DataTemplate><TextBlock Text="{Binding}"/></DataTemplate>
  </ListBox.ItemTemplate>
</ListBox>"#;
    let mut document = Document::new(original).unwrap();
    let owner = document.ast().root();
    let wrapper = document.ast().element_children(owner)[0];
    let mut slot = ItemTemplateSlot::read(
        &document,
        owner,
        ItemTemplateMember::ItemTemplate,
        ItemTemplateDeclaration::Element(wrapper),
        None,
    )
    .unwrap();
    // A native column can require its template. Extraction keeps it assigned.
    slot.can_reset = false;
    let patches = slot
        .plan_resource_extraction(&document, &SOURCES, owner, "{Account Row}")
        .unwrap();
    document
        .apply_text_patches(document.revision(), "Extract data template", patches)
        .unwrap();
    assert!(document.source().contains("x:Key=\"{}{Account Row}\""));
    assert!(document
        .source()
        .contains("ResourceKey=\"{}{Account Row}\""));
    let first = document.ast().element_children(owner)[0];
    assert_eq!(
        document.ast().node(first).unwrap().local_name(),
        "ListBox.Resources"
    );
    document.undo().unwrap();
    assert_eq!(document.source(), original);
}
