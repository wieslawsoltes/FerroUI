use super::*;
use ferroui_controls::testing::{TestServices, UnitTestApplication};
use ferroui_controls::{ContentControl, Control, Window};
use ferroui_mcp::Permissions;
use std::{cell::RefCell, rc::Rc};

#[test]
fn dock_flow_uses_native_order_and_protects_the_remaining_slot() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let source = r#"<DockPanel xmlns="https://github.com/ferroui"
    xmlns:c="using:FerroUI.Controls" Name="Layout" Width="240" Height="140"
    LastChildFill="True" HorizontalSpacing="8" VerticalSpacing="{Binding Gap}">
  <Border Name="Rail" Width="56" Height="24" c:DockPanel.Dock="Left" />
  <Border Name="Bound" Height="20" DockPanel.Dock="{Binding Edge}" />
  <Border Name="Body" Height="24" DockPanel.Dock="Bottom" />
</DockPanel>"#;
    let host = ContentControl::new();
    let session = Rc::new(RefCell::new(
        DesignerSession::new(source, host.clone()).unwrap(),
    ));
    let window = Window::new();
    window.set_width(300.0);
    window.set_height(180.0);
    window.set_content(Some(Control::boxed(host)));
    window.show();
    let refresh = || {
        window.update_layout();
        session.borrow_mut().refresh_runtime_mapping();
    };
    refresh();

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
    let args = |node, owner, key: &str, value: &str| json!({"node":node,"field_node":owner,"key":key,"value":value,"expected_revision":revision()});
    let layout = id("Layout");
    let rail = id("Rail");
    let bound = id("Bound");
    let body = id("Body");
    let model = query(layout);
    assert_eq!(model["type"], "DockPanel");
    assert!(model.get("mainAxis").is_none());
    assert!(model.get("child").is_none());
    assert_eq!(field(&model, "LastChildFill")["value"], "True");
    assert_eq!(field(&model, "HorizontalSpacing")["minimum"], 0.0);
    assert_eq!(field(&model, "VerticalSpacing")["enabled"], false);
    assert_eq!(field(&query(bound), "DockPanel.Dock")["enabled"], false);

    let filling = query(body);
    assert_eq!(filling["panel"], layout);
    assert_eq!(filling["child"], body);
    let edge = field(&filling, "DockPanel.Dock");
    assert_eq!(edge["value"], "Bottom");
    assert_eq!(edge["enabled"], false);
    assert_eq!(
        edge["disabledReason"],
        "The last child fills the remaining space. Turn off Fill last child to choose an edge."
    );
    let stale = args(body, body, "DockPanel.Dock", "Top");
    assert!(studio.flow_layout_source_plan(&stale).is_err());
    assert!(
        studio
            .flow_layout_source_plan(&args(rail, layout, "HorizontalSpacing", "-4"))
            .is_err()
    );
    assert_eq!(
        studio
            .flow_layout_source_plan(&args(rail, rail, "DockPanel.Dock", "Right"))
            .unwrap(),
        [Edit::SetAttribute {
            node: rail,
            name: "c:DockPanel.Dock".into(),
            value: "Right".into()
        }],
    );

    studio
        .call(
            FLOW_LAYOUT_EDIT,
            &args(body, layout, "LastChildFill", "False"),
            write,
        )
        .unwrap();
    refresh();
    let active = field(&query(body), "DockPanel.Dock").clone();
    assert_eq!(active["enabled"], true);
    assert_eq!(active["value"], "Bottom");
    assert!(studio.flow_layout_source_plan(&stale).is_err());
    let before = session.borrow().authored_source().to_owned();
    session.borrow_mut().select([body]);
    studio
        .call(
            FLOW_LAYOUT_EDIT,
            &args(body, body, "DockPanel.Dock", "Top"),
            write,
        )
        .unwrap();
    refresh();
    assert_eq!(field(&query(body), "DockPanel.Dock")["value"], "Top");
    assert_eq!(session.borrow().selection(), &[body]);
    studio
        .call(
            "designer_undo",
            &json!({"expected_revision":revision()}),
            write,
        )
        .unwrap();
    assert_eq!(session.borrow().authored_source(), before);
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
