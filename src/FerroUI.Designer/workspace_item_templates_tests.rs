use super::*;
use ferroui_base::{interactivity::RoutedEventArgs, Ref};
use ferroui_controls::{
    automation::AutomationProperties,
    testing::{TestServices, UnitTestApplication},
    ContentControl, Window,
};
use ferroui_markup_xaml::FromXamlObject;

const SOURCE: &str = include_str!("../../docs/designer/samples/fixtures/ItemTemplatesWorkbench.xaml");

#[cfg(feature = "mcp")]
#[test]
fn rust_template_canvas_and_column_actions_use_original_source() {
    use crate::mcp::DesignerMcp;
    use ferroui_controls::TextBox;
    use ferroui_mcp::{Permissions, UiToolProvider};
    use serde_json::json;

    const RUST: &str = include_str!("../../docs/designer/samples/fixtures/template_workbench.rs");
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let uri = ferroui_designer_project::file_uri(std::env::temp_dir().join("template_workbench.rs")).unwrap();
    let workspace = DesignerWorkspace::with_uri(RUST, uri).unwrap();
    let window = Window::new();
    window.set_width(1240.0);
    window.set_height(840.0);
    window.set_content(Some(Control::boxed(workspace.control())));
    window.show();
    window.update_layout();
    let session = workspace.session();

    let flyout = |command| {
        let anchor = workspace.control().get_control::<Button>(command);
        assert!(anchor.is_visible());
        let flyout = anchor.flyout().and_then(|value| value.cast::<Flyout>()).unwrap();
        flyout.show_at(&anchor);
        flyout
    };
    let content = |flyout: &Flyout| Ref::<Control>::from_xaml_object(&flyout.content().unwrap()).unwrap();
    let click = |body: &Ref<Control>, name| {
        let control = body.get_logical_descendants().find(|control| {
            AutomationProperties::get_name(control).as_deref() == Some(name)
        }).and_then(|control| control.cast::<Button>()).unwrap();
        control.raise_event(&RoutedEventArgs::with_event(Button::click_event()));
    };

    let owner = session.borrow().document().ast().find_name("Directory").unwrap();
    session.borrow_mut().select([owner]);
    workspace.refresh(true);
    click(&content(&flyout("EditItemTemplates")), "Edit template on canvas");
    assert_eq!(session.borrow().rust_template_property(), Some(ItemTemplateMember::ItemTemplate));
    assert!(workspace.control().get_control::<Control>("ComponentScopeBar").is_visible());
    let text = session.borrow().document().ast().find_name("CustomerTitle").unwrap();
    session.borrow_mut().set_property(&[text], "Text", "Account profile 🧭").unwrap();
    assert_eq!(session.borrow().authored_source(), RUST.replace("Customer profile 🧭", "Account profile 🧭"));
    session.borrow_mut().undo().unwrap();
    workspace.return_to_document().unwrap();
    let active = session.borrow();
    assert_eq!(active.authored_source(), RUST);
    assert_eq!(active.selection(), &[active.document().ast().find_name("Directory").unwrap()]);
    let table = active.document().ast().find_name("Accounts").unwrap();
    drop(active);

    session.borrow_mut().select([table]);
    workspace.refresh(true);
    click(&content(&flyout("EditColumns")), "Edit cell template");
    let anchor = workspace.control().get_control::<Button>("EditItemTemplates");
    let popup = anchor.flyout().and_then(|value| value.cast::<Flyout>()).unwrap();
    let body = content(&popup);
    let input = body.get_logical_descendants().find_map(|node| node.cast::<TextBox>()).unwrap();
    input.set_text(Some("Customer"));
    click(&body, "Create inline Rust template");
    assert!(session.borrow().authored_source().contains(".cell_template(::ferroui_view::template::<Customer, _>"));

    let provider = DesignerMcp::with_workspace(&workspace);
    let column = ferroui_designer_tools::table_columns(session.borrow().document(), table).unwrap().columns[0].node;
    let report = provider.call("designer_item_templates", &json!({"node":column}), Permissions::default()).unwrap();
    assert_eq!(report["slots"][0]["canReset"], true);
    let args = json!({"node":column,"property":"CellTemplate","action":"reset",
        "expected_model":report["model"],"expected_revision":report["revision"]});
    let write = Permissions { allow_property_writes: true, ..Default::default() };
    provider.call("designer_item_template", &args, write).unwrap();
    assert!(provider.call("designer_item_template", &args, write).is_err());
    assert_eq!(session.borrow().authored_source(), RUST);
    session.borrow_mut().undo().unwrap();
    session.borrow_mut().undo().unwrap();
    assert_eq!(session.borrow().authored_source(), RUST);
    window.close();
}

#[test]
fn studio_control_template_actions_use_the_selected_control_and_compatible_resources() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let source = r#"<StackPanel xmlns="https://github.com/ferroui" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml">
        <StackPanel.Resources>
            <ResourceDictionary>
                <ControlTemplate x:Key="FromBase" TargetType="ContentControl"><Border /></ControlTemplate>
                <ControlTemplate x:Key="InputOnly" TargetType="TextBox"><Border><TextPresenter x:Name="PART_TextPresenter" /></Border></ControlTemplate>
            </ResourceDictionary>
        </StackPanel.Resources>
        <Button Name="Action" Content="Continue" />
        <TextBox Name="Input" Text="Customer name" />
    </StackPanel>"#;
    let workspace = DesignerWorkspace::new(source).unwrap();
    let window = Window::new();
    window.set_width(1100.0);
    window.set_height(750.0);
    window.set_content(Some(Control::boxed(workspace.control())));
    window.show();
    window.update_layout();
    let session = workspace.session();
    let owner = session.borrow().document().ast().find_name("Action").unwrap();
    let property = ItemTemplateMember::Template;
    let choices = session.borrow().local_template_resources(owner, property).unwrap();
    assert_eq!(choices.iter().map(|choice| choice.key.as_str()).collect::<Vec<_>>(), ["FromBase"]);
    session.borrow_mut().select([owner]);
    workspace.refresh(true);
    let slot = session.borrow().item_template_slot(owner, property).unwrap();
    assert!(slot.reason.is_none(), "{:?}: {:?}", slot.reason, session.borrow().preview_status());
    let anchor = workspace.control().get_control::<Button>("EditItemTemplates");
    assert!(anchor.is_visible());
    let flyout = anchor.flyout().and_then(|value| value.cast::<Flyout>()).unwrap();
    flyout.show_at(&anchor);
    let body = Ref::<Control>::from_xaml_object(&flyout.content().unwrap()).unwrap();
    let create = body.get_logical_descendants().find(|control| {
        AutomationProperties::get_name(control).as_deref() == Some("Create inline template")
    }).and_then(|control| control.cast::<Button>()).unwrap();
    create.raise_event(&RoutedEventArgs::with_event(Button::click_event()));
    let mut session = session.borrow_mut();
    assert!(matches!(session.item_template_slot(owner, property).unwrap().value, ItemTemplateValue::Inline { .. }));
    session.preview_item_template(owner, property).unwrap();
    assert_eq!(session.definition_scope().unwrap().options.target_type.as_deref(), Some("Button"));
    session.exit_definition_scope().unwrap();
    session.undo().unwrap();
    assert_eq!(session.document().source(), source);
    let input = session.document().ast().find_name("Input").unwrap();
    session.edit_item_template(input, property, ItemTemplateChange::CreateInline).unwrap();
    let scaffold = session.item_template_slot(input, property).unwrap().value.definition().unwrap();
    assert!(session.document().ast().subtree(scaffold).any(|node| node.xaml_name() == Some("PART_TextPresenter")));
    assert!(session.can_manipulate(), "{:?}", session.preview_status());
    session.preview_item_template(input, property).unwrap();
    assert_eq!(session.definition_scope().unwrap().options.target_type.as_deref(), Some("TextBox"));
    drop(session);
    flyout.hide();
    window.close();
}

#[test]
fn item_template_scope_uses_the_selected_fixture_and_restores_the_list_selection() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let host = ContentControl::new();
    let mut session = crate::DesignerSession::new(SOURCE, host.clone()).unwrap();
    let window = Window::new();
    window.set_width(780.0);
    window.set_height(580.0);
    window.set_content(Some(Control::boxed(host)));
    window.show();
    window.update_layout();
    let owner = session.document().ast().find_name("Directory").unwrap();
    let title = session.document().ast().find_name("CustomerName").unwrap();
    session.select([owner]);
    let slots = session.item_template_slots(owner).unwrap();
    assert!(matches!(
        slots[0].value,
        ItemTemplateValue::Resource {
            definition: Some(_),
            ..
        }
    ));
    session
        .preview_item_template(owner, ItemTemplateMember::ItemTemplate)
        .unwrap();
    window.update_layout();
    session.preview.rebuild_map(&session.document);
    assert!(
        session
            .preview_notices()
            .iter()
            .any(|notice| notice.contains("Customers fixture")),
        "{:?}",
        session.preview_notices()
    );
    let text = |session: &crate::DesignerSession| {
        session
            .preview
            .visual(title)
            .and_then(|node| node.cast::<TextBlock>())
            .and_then(|text| text.text())
    };
    assert_eq!(text(&session).as_deref(), Some("Alpine & Co."));
    session.set_design_fixture(Some("Trial".into())).unwrap();
    window.update_layout();
    session.preview.rebuild_map(&session.document);
    assert_eq!(text(&session).as_deref(), Some("Cedar Systems"));
    assert_eq!(session.document().source(), SOURCE);
    session.exit_definition_scope().unwrap();
    assert_eq!(session.selection(), [owner]);
    window.close();
}

#[test]
fn studio_item_template_button_edits_once_and_retires_the_old_action() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let workspace = DesignerWorkspace::new(SOURCE).unwrap();
    let window = Window::new();
    window.set_width(1240.0);
    window.set_height(840.0);
    window.set_content(Some(Control::boxed(workspace.control())));
    window.show();
    window.update_layout();
    let session = workspace.session();
    let owner = session
        .borrow()
        .document()
        .ast()
        .find_name("ReviewQueue")
        .unwrap();
    session.borrow_mut().select([owner]);
    workspace.refresh(true);
    let anchor = workspace
        .control()
        .get_control::<Button>("EditItemTemplates");
    assert!(anchor.is_visible());
    let flyout = anchor
        .flyout()
        .and_then(|value| value.cast::<Flyout>())
        .unwrap();
    flyout.show_at(&anchor);
    let body = Ref::<Control>::from_xaml_object(&flyout.content().unwrap()).unwrap();
    let create = body
        .get_logical_descendants()
        .find(|control| {
            AutomationProperties::get_name(control).as_deref() == Some("Create inline template")
        })
        .and_then(|control| control.cast::<Button>())
        .unwrap();
    create.raise_event(&RoutedEventArgs::with_event(Button::click_event()));
    let revision = session.borrow().document().revision();
    assert!(matches!(
        session.borrow().item_template_slots(owner).unwrap()[0].value,
        ItemTemplateValue::Inline { .. }
    ));
    create.raise_event(&RoutedEventArgs::with_event(Button::click_event()));
    assert_eq!(session.borrow().document().revision(), revision);
    session.borrow_mut().undo().unwrap();
    assert_eq!(session.borrow().document().source(), SOURCE);
    flyout.hide();
    window.close();
}

#[test]
fn studio_extract_template_reviews_cancel_and_commits_in_one_undo() {
    use ferroui_controls::TextBox;

    let _app = UnitTestApplication::start(TestServices::styled_window());
    let source = r##"<StackPanel xmlns="https://github.com/ferroui"
    xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml">
    <StackPanel.Resources>
        <SolidColorBrush x:Key="Accent" Color="#FF156591"/>
    </StackPanel.Resources>
    <Button Name="Action" Content="Open review">
        <Button.Template>
            <ControlTemplate TargetType="Button">
                <Border Background="{StaticResource Accent}"/>
            </ControlTemplate>
        </Button.Template>
    </Button>
</StackPanel>"##;
    let workspace = DesignerWorkspace::new(source).unwrap();
    let window = Window::new();
    window.set_width(1240.0);
    window.set_height(840.0);
    window.set_content(Some(Control::boxed(workspace.control())));
    window.show();
    window.update_layout();
    let session = workspace.session();
    let owner = session
        .borrow()
        .document()
        .ast()
        .find_name("Action")
        .unwrap();
    session.borrow_mut().select([owner]);
    workspace.refresh(true);
    let anchor = workspace
        .control()
        .get_control::<Button>("EditItemTemplates");
    let popup = anchor
        .flyout()
        .and_then(|value| value.cast::<Flyout>())
        .unwrap();

    let find_control = |name: &str| {
        let body = Ref::<Control>::from_xaml_object(&popup.content().unwrap()).unwrap();
        body.get_logical_descendants()
            .find(|control| AutomationProperties::get_name(control).as_deref() == Some(name))
            .unwrap_or_else(|| panic!("Missing extraction control {name}"))
    };
    let click = |name| {
        find_control(name)
            .cast::<Button>()
            .unwrap()
            .raise_event(&RoutedEventArgs::with_event(Button::click_event()));
    };
    let review = || {
        popup.show_at(&anchor);
        click("Extract to Template Resource…");
        find_control("Template resource key")
            .cast::<TextBox>()
            .unwrap()
            .set_text(Some("ActionCard"));
        click("Review template extraction");
        window.update_layout();
        let proposed = find_control("Proposed source").cast::<TextBox>().unwrap();
        assert!(
            proposed
                .text()
                .unwrap()
                .contains(r#"<StaticResource ResourceKey="ActionCard" />"#)
        );
        assert_eq!(session.borrow().document().source(), source);
        assert!(!session.borrow().document().can_undo());
    };

    review();
    let retired_apply = find_control("Apply template extraction")
        .cast::<Button>()
        .unwrap();
    click("Cancel template extraction");
    assert!(!popup.is_open());
    retired_apply.raise_event(&RoutedEventArgs::with_event(Button::click_event()));
    assert_eq!(session.borrow().document().source(), source);
    assert!(!session.borrow().document().can_undo());

    review();
    retired_apply.raise_event(&RoutedEventArgs::with_event(Button::click_event()));
    assert_eq!(session.borrow().document().source(), source);
    click("Apply template extraction");
    let mut session = session.borrow_mut();
    let slot = session
        .item_template_slot(owner, ItemTemplateMember::Template)
        .unwrap();
    assert!(matches!(slot.value, ItemTemplateValue::Resource { key, .. } if key == "ActionCard"));
    assert!(
        session
            .document()
            .source()
            .contains(r#"x:Key="ActionCard""#)
    );
    assert!(
        session
            .document()
            .source()
            .contains("{StaticResource Accent}")
    );
    session.undo().unwrap();
    assert_eq!(session.document().source(), source);
    assert!(!session.document().can_undo());
    drop(session);
    popup.hide();
    window.close();
}

#[test]
fn a_required_tree_grid_cell_template_cannot_be_reset() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let source = include_str!("../../docs/designer/samples/fixtures/ColumnsWorkbench.xaml");
    let mut session = crate::DesignerSession::new(source, ContentControl::new()).unwrap();
    let node = session
        .document()
        .ast()
        .nodes_in_source_order()
        .find(|node| node.local_name() == "TreeDataGridTemplateColumn")
        .unwrap()
        .id;
    let slots = session.item_template_slots(node).unwrap();
    assert!(slots
        .iter()
        .any(|slot| slot.property == ItemTemplateMember::CellTemplate && !slot.can_reset));
    assert!(session
        .edit_item_template(
            node,
            ItemTemplateMember::CellTemplate,
            ItemTemplateChange::Reset
        )
        .unwrap_err()
        .contains("requires an item template"));
    assert_eq!(session.document().source(), source);
}

#[test]
fn studio_edits_an_included_template_in_its_own_tab_with_the_consumer_fixture() {
    use ferroui_designer_core::{Document, Edit};
    use ferroui_designer_project::{file_uri, Solution};
    use std::{fs, path::PathBuf};

    struct Files(PathBuf);
    impl Drop for Files {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    const VIEW: &str =
        include_str!("../../docs/designer/samples/fixtures/IncludedItemTemplates.xaml");
    const DICTIONARY: &str =
        include_str!("../../docs/designer/samples/fixtures/Templates/Customer Rows.xaml");
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let root = Files(
        std::env::temp_dir().join(format!("ferroui-included-template-{}", std::process::id())),
    );
    fs::create_dir_all(root.0.join("Templates")).unwrap();
    fs::write(root.0.join("Directory.xaml"), VIEW).unwrap();
    let dictionary = root.0.join("Templates/Customer Rows.xaml");
    fs::write(&dictionary, DICTIONARY).unwrap();
    let view_uri = file_uri(root.0.canonicalize().unwrap().join("Directory.xaml")).unwrap();
    let dictionary_uri = file_uri(dictionary.canonicalize().unwrap()).unwrap();
    let workspace = DesignerWorkspace::with_uri(VIEW, view_uri.clone()).unwrap();
    workspace
        .set_solution(Solution::discover(&root.0).unwrap())
        .unwrap();
    let window = Window::new();
    window.set_width(1240.0);
    window.set_height(840.0);
    window.set_content(Some(Control::boxed(workspace.control())));
    window.show();
    window.update_layout();
    let session = workspace.session();
    let owner = session
        .borrow()
        .document()
        .ast()
        .find_name("Directory")
        .unwrap();
    let target = {
        let session = session.borrow();
        let slot = session
            .item_template_slot(owner, ItemTemplateMember::ItemTemplate)
            .unwrap();
        session
            .included_item_template_preview(&slot)
            .unwrap()
            .unwrap()
    };
    assert_eq!(target.source.location.uri, dictionary_uri);
    let stale = Document::new(DICTIONARY.replace("FontSize=\"16\"", "FontSize=\"17\"")).unwrap();
    assert!(target.source.node_in(&stale, &dictionary_uri).is_err());
    workspace.open_included_template(target).unwrap();
    window.update_layout();
    let mut active = session.borrow_mut();
    assert_eq!(active.document_uri(), dictionary_uri);
    assert_eq!(active.definition_scope().unwrap().title, "CustomerRow");
    let name = active.document().ast().find_name("CustomerName").unwrap();
    active.refresh_runtime_mapping();
    assert_eq!(
        active
            .preview
            .visual(name)
            .and_then(|visual| visual.cast::<TextBlock>())
            .and_then(|text| text.text())
            .as_deref(),
        Some("Alpine & Co.")
    );
    active
        .apply(
            "Change row text size",
            vec![Edit::SetAttribute {
                node: name,
                name: "FontSize".into(),
                value: "24".into(),
            }],
        )
        .unwrap();
    assert!(active
        .authored_source()
        .contains("Name=\"CustomerName\" FontSize=\"24\""));
    active.undo().unwrap();
    assert_eq!(active.authored_source(), DICTIONARY);
    drop(active);
    workspace.return_to_document().unwrap();
    assert_eq!(session.borrow().document_uri(), view_uri);
    assert_eq!(session.borrow().authored_source(), VIEW);
    #[cfg(feature = "mcp")]
    {
        use crate::mcp::{DesignerMcp, Permissions};
        use ferroui_mcp::UiToolProvider;
        use serde_json::json;

        let provider = DesignerMcp::with_workspace(&workspace);
        let read = provider
            .call(
                "designer_item_templates",
                &json!({"node": owner}),
                Permissions::default(),
            )
            .unwrap();
        let revision = session.borrow().document().revision();
        let permission = || Permissions {
            allow_property_writes: true,
            ..Default::default()
        };
        provider
            .call(
                "designer_item_template",
                &json!({
                    "node": owner, "property": "ItemTemplate", "action": "preview",
                    "expected_revision": revision, "expected_model": read["model"],
                }),
                permission(),
            )
            .unwrap();
        assert_eq!(session.borrow().document_uri(), dictionary_uri);
        let revision = session.borrow().document().revision();
        provider
            .call(
                "designer_definition",
                &json!({"action": "exit", "expected_revision": revision}),
                permission(),
            )
            .unwrap();
        assert_eq!(session.borrow().document_uri(), view_uri);
    }
    window.close();
}
