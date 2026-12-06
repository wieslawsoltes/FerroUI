use super::*;
use ferroui_controls::testing::{TestServices, UnitTestApplication};
use ferroui_controls::{ContentControl, Control, Window};
use ferroui_mcp::Permissions;
use std::{cell::RefCell, rc::Rc};

#[test]
fn arrangement_preserves_the_anchor_cross_axis_and_one_step_undo() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let source = r#"<StackPanel xmlns="https://github.com/ferroui"
    xmlns:c="using:FerroUI.Controls">
  <Canvas Name="Layout" Width="450" Height="140">
    <Border Name="A" Canvas.Left="24" Canvas.Top="12" Width="48" Height="28" />
    <Border Name="B" c:Canvas.Left="116" Canvas.Top="12" Canvas.Bottom="{Binding KeepCross}"
            Width="64" Height="28" />
    <Border Name="C" Canvas.Left="252" Canvas.Top="12" Width="78" Height="28" />
    <Border Name="Bound" Canvas.Left="350" Canvas.Top="12" Canvas.Right="{Binding KeepAnchor}"
            Width="45" Height="28" />
  </Canvas>
  <Canvas Width="450" Height="30">
    <Border Name="Other" Width="25" Height="24" />
  </Canvas>
</StackPanel>"#;
    let host = ContentControl::new();
    let session = Rc::new(RefCell::new(
        DesignerSession::new(source, host.clone()).unwrap(),
    ));
    let window = Window::new();
    window.set_width(500.0);
    window.set_height(270.0);
    window.set_content(Some(Control::boxed(host)));
    window.show();
    let refresh = || {
        window.update_layout();
        session.borrow_mut().refresh_runtime_mapping();
    };
    refresh();

    let studio = DesignerMcp::new(&session);
    let id = |name| session.borrow().document().ast().find_name(name).unwrap();
    let select = |nodes: &[NodeId]| session.borrow_mut().select(nodes.iter().copied());
    let a = id("A");
    let b = id("B");
    let c = id("C");
    let requested = [c, a, b];
    select(&[a]);
    session.borrow_mut().set_layers_locked(&[b], true).unwrap();
    assert!(
        studio
            .arrangement_query(&json!({}), &requested, None)
            .is_err()
    );
    session.borrow_mut().set_layers_locked(&[b], false).unwrap();
    let first = studio
        .arrangement_query(&json!({}), &requested, None)
        .unwrap();
    assert_eq!(session.borrow().selection(), &[a]);
    assert!(
        studio
            .arrangement_query(&json!({"gap":8}), &[a, id("Bound")], None)
            .is_err()
    );
    assert!(
        studio
            .arrangement_query(&json!({}), &[a, id("Other")], None)
            .is_err()
    );
    assert!(studio.arrangement_query(&json!({}), &[a, a], None).is_err());
    assert_eq!(first["parent"], id("Layout"));
    assert_eq!(first["axis"], "horizontal");
    assert_eq!(first["gaps"], json!([44.0, 72.0]));
    assert_eq!(first["gap"].as_f64(), Some(58.0));
    assert_eq!(first["edit_count"], 1);
    let items = first["items"].as_array().unwrap();
    assert_eq!(items[0]["node"], a);
    assert_eq!(items[0]["before"], items[0]["after"]);
    assert_eq!(
        items[1]["after"]["x"].as_f64().unwrap() - items[1]["before"]["x"].as_f64().unwrap(),
        14.0
    );
    assert_eq!(items[2]["node"], c);
    assert_eq!(items[2]["before"], items[2]["after"]);

    let revision = || session.borrow().document().revision();
    let args =
        json!({"gap":first["gap"],"expected_model":first["model"],"expected_revision":revision()});
    assert!(studio.arrangement_source_plan(&args, &[a, b, c]).is_err());
    assert_eq!(
        studio.arrangement_source_plan(&args, &requested).unwrap(),
        [Edit::SetAttribute {
            node: b,
            name: "c:Canvas.Left".into(),
            value: "130".into()
        }],
    );
    let write = Permissions {
        allow_property_writes: true,
        ..Default::default()
    };
    select(&requested);
    studio.call(ARRANGEMENT_EDIT, &args, write).unwrap();
    refresh();
    let rewritten = source.replace("c:Canvas.Left=\"116\"", "c:Canvas.Left=\"130\"");
    assert_eq!(session.borrow().authored_source(), rewritten);
    assert_eq!(session.borrow().selection(), &requested);
    assert!(studio.call(ARRANGEMENT_EDIT, &args, write).is_err());

    let equal = studio
        .call(ARRANGEMENT, &json!({}), Permissions::default())
        .unwrap();
    assert_eq!(equal["edit_count"], 0);
    let unchanged = revision();
    studio
        .call(
            ARRANGEMENT_EDIT,
            &json!({"expected_model":equal["model"],"expected_revision":unchanged}),
            write,
        )
        .unwrap();
    assert_eq!(revision(), unchanged);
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
