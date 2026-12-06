use super::*;
use ferroui_controls::testing::{TestServices, UnitTestApplication};
use ferroui_controls::{ContentControl, Control, Window};
use ferroui_mcp::Permissions;
use std::{cell::RefCell, rc::Rc};

#[test]
fn flow_model_keeps_checked_panel_and_item_edits_in_one_source_transaction() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let source = r#"<StackPanel xmlns="https://github.com/ferroui" xmlns:c="using:FerroUI.Controls">
  <ReversibleStackPanel Name="Menu" Orientation="Horizontal" c:StackPanel.Spacing="4">
    <Border Name="MenuItem" VerticalAlignment="Center" Height="25" />
  </ReversibleStackPanel>
  <FlexPanel Name="Cards" Direction="Row" RowSpacing="{Binding Gap}">
    <Border Name="Card" Width="80" Height="25" c:Flex.AlignSelf="FlexStart" />
  </FlexPanel>
  <Border Name="Unrelated" />
</StackPanel>"#;
    let host = ContentControl::new();
    let session = Rc::new(RefCell::new(
        DesignerSession::new(source, host.clone()).unwrap(),
    ));
    let window = Window::new();
    window.set_width(440.0);
    window.set_height(260.0);
    window.set_content(Some(Control::boxed(host)));
    window.show();
    window.update_layout();
    session.borrow_mut().refresh_runtime_mapping();

    let studio = DesignerMcp::new(&session);
    let id = |name| session.borrow().document().ast().find_name(name).unwrap();
    let query = |node| {
        studio
            .call(FLOW_LAYOUT, &json!({"node":node}), Permissions::default())
            .unwrap()
    };
    let revision = || session.borrow().document().revision();
    let write = Permissions {
        allow_property_writes: true,
        ..Default::default()
    };
    let edit = |node: NodeId, owner: NodeId, key: &str, value: &str, revision: u64| json!({"node":node,"field_node":owner,"key":key,"value":value,"expected_revision":revision});
    let menu = query(id("MenuItem"));
    assert_eq!(menu["panel"], id("Menu"));
    assert_eq!(menu["child"], id("MenuItem"));
    assert_eq!(menu["mainAxis"], "horizontal");
    assert_eq!(field(&menu, "VerticalAlignment")["value"], "Center");
    assert_eq!(field(&menu, "ReverseOrder")["value"], "False");
    assert_eq!(field(&menu, "Spacing")["authored"], "4");
    assert!(field(&menu, "Spacing").get("minimum").is_none());
    let tighter = edit(id("MenuItem"), id("Menu"), "Spacing", "-8", revision());
    assert_eq!(
        studio.flow_layout_source_plan(&tighter).unwrap(),
        [Edit::SetAttribute {
            node: id("Menu"),
            name: "c:StackPanel.Spacing".into(),
            value: "-8".into(),
        }],
    );

    let cards = query(id("Card"));
    assert_eq!(cards["panel"], id("Cards"));
    assert_eq!(field(&cards, "Flex.AlignSelf")["value"], "FlexStart");
    assert_eq!(field(&cards, "Flex.Grow")["value"], "0");
    assert_eq!(field(&cards, "Flex.Grow")["minimum"].as_f64(), Some(0.0));
    assert_eq!(field(&cards, "RowSpacing")["enabled"], false);
    let unchanged = edit(id("Card"), id("Cards"), "Direction", "Row", revision());
    assert!(
        studio
            .flow_layout_source_plan(&unchanged)
            .unwrap()
            .is_empty()
    );
    let clear = edit(id("Card"), id("Card"), "Flex.AlignSelf", "Auto", revision());
    assert_eq!(
        studio.flow_layout_source_plan(&clear).unwrap(),
        [Edit::RemoveAttribute {
            node: id("Card"),
            name: "c:Flex.AlignSelf".into()
        }],
    );
    for args in [
        edit(id("Card"), id("Menu"), "Spacing", "8", revision()),
        edit(
            id("Card"),
            id("Cards"),
            "Direction",
            "Horizontal",
            revision(),
        ),
        edit(id("Card"), id("Card"), "Flex.Grow", "-0.5", revision()),
        edit(id("Card"), id("Cards"), "RowSpacing", "12", revision()),
    ] {
        assert!(studio.call(FLOW_LAYOUT_EDIT, &args, write).is_err());
    }
    assert!(query(id("Unrelated"))["child"].is_number());
    let menu_item = id("MenuItem");
    session.borrow_mut().select([menu_item]);
    studio.call(FLOW_LAYOUT_EDIT, &tighter, write).unwrap();
    assert!(studio.call(FLOW_LAYOUT_EDIT, &tighter, write).is_err());
    assert_eq!(session.borrow().selection(), &[menu_item]);
    assert_eq!(
        session.borrow().authored_source(),
        source.replace("Spacing=\"4\"", "Spacing=\"-8\"")
    );
    studio
        .call(
            "designer_undo",
            &json!({"expected_revision":revision()}),
            write,
        )
        .unwrap();
    assert_eq!(session.borrow().authored_source(), source);
    window.close();
}

#[test]
fn wrap_flow_resolves_the_native_owner_and_preserves_automatic_item_sources() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let source = r#"<Border xmlns="https://github.com/ferroui" xmlns:c="using:FerroUI.Controls">
  <Border.Styles>
    <Style Selector="WrapPanel"><Setter Property="ItemHeight" Value="44" /></Style>
  </Border.Styles>
  <WrapPanel Name="Tiles" c:WrapPanel.ItemWidth="96" LineSpacing="{Binding Gap}">
    <Border Name="Tile" Width="60" Height="25" />
  </WrapPanel>
</Border>"#;
    let host = ContentControl::new();
    let session = Rc::new(RefCell::new(
        DesignerSession::new(source, host.clone()).unwrap(),
    ));
    let window = Window::new();
    window.set_width(440.0);
    window.set_height(260.0);
    window.set_content(Some(Control::boxed(host)));
    window.show();
    let refresh = || {
        window.update_layout();
        session.borrow_mut().refresh_runtime_mapping();
    };
    refresh();

    let studio = DesignerMcp::new(&session);
    let id = |name| session.borrow().document().ast().find_name(name).unwrap();
    let query = || {
        studio
            .call(
                FLOW_LAYOUT,
                &json!({"node":id("Tile")}),
                Permissions::default(),
            )
            .unwrap()
    };
    let revision = || session.borrow().document().revision();
    let write = Permissions {
        allow_property_writes: true,
        ..Default::default()
    };
    let args = |key: &str, value: &str| json!({"node":id("Tile"),"field_node":id("Tiles"),"key":key,"value":value,"expected_revision":revision()});
    let model = query();
    assert_eq!(model["panel"], id("Tiles"));
    assert_eq!(model["child"], id("Tile"));
    assert_eq!(model["mainAxis"], "horizontal");
    assert_eq!(field(&model, "ItemsAlignment")["value"], "Start");
    assert_eq!(field(&model, "ItemsStretch")["value"], "None");
    assert_eq!(field(&model, "ItemWidth")["group"], "main");
    assert_eq!(field(&model, "ItemWidth")["value"], "96");
    assert_eq!(field(&model, "ItemWidth")["allowAuto"], true);
    assert_eq!(field(&model, "ItemHeight")["group"], "cross");
    assert_eq!(field(&model, "ItemHeight")["value"], "44");
    assert!(field(&model, "ItemHeight").get("authored").is_none());
    assert_eq!(field(&model, "LineSpacing")["enabled"], false);
    assert!(
        model["fields"]
            .as_array()
            .unwrap()
            .iter()
            .all(|field| field["node"] == id("Tiles"))
    );
    for request in [
        args("ItemWidth", "-1"),
        args("ItemSpacing", "Auto"),
        args("ItemsAlignment", "FlexStart"),
        args("ItemsStretch", "StretchAll"),
        args("LineSpacing", "4"),
    ] {
        assert!(studio.flow_layout_source_plan(&request).is_err());
    }
    assert_eq!(
        studio
            .flow_layout_source_plan(&args("ItemWidth", "Auto"))
            .unwrap(),
        [Edit::SetAttribute {
            node: id("Tiles"),
            name: "c:WrapPanel.ItemWidth".into(),
            value: "NaN".into(),
        }],
    );
    studio
        .call(FLOW_LAYOUT_EDIT, &args("ItemHeight", "Auto"), write)
        .unwrap();
    refresh();
    let edited = query();
    assert_eq!(field(&edited, "ItemHeight")["value"], "Auto");
    assert_eq!(field(&edited, "ItemHeight")["authored"], "NaN");
    assert!(
        session
            .borrow()
            .authored_source()
            .contains("Property=\"ItemHeight\" Value=\"44\"")
    );
    studio
        .call(
            "designer_undo",
            &json!({"expected_revision":revision()}),
            write,
        )
        .unwrap();
    assert_eq!(session.borrow().authored_source(), source);
    window.close();
}

fn field<'a>(model: &'a Value, key: &str) -> &'a Value {
    model["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|field| field["key"] == key)
        .unwrap()
}
