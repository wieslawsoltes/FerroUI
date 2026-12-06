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
  <Canvas Name="Layout" Width="450" Height="140" UseLayoutRounding="True">
    <Border Name="A" Canvas.Left="24" Canvas.Top="12" Width="48" Height="28" />
    <Border Name="B" c:Canvas.Left="116" Canvas.Top="12" Canvas.Bottom="{Binding KeepCross}"
            Width="64" Height="28" />
    <Border Name="C" Canvas.Left="252" Canvas.Top="12" Width="78" Height="28" />
    <Border Name="Bound" Canvas.Left="350" Canvas.Top="12" Canvas.Right="{Binding KeepAnchor}"
            Width="45" Height="28" />
    <Border Name="IntegerAnchor" Canvas.Left="3" Canvas.Top="64" Width="40" Height="16" />
    <Border Name="HalfAnchor" Canvas.Left="2.5" Canvas.Top="90" Width="40" Height="16" />
    <Border Name="Scaled" Canvas.Left="170" Canvas.Top="84" Width="48" Height="28"
            RenderTransform="scale(2)" />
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
    let id_layout = id("Layout");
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
    let off_grid = studio.arrangement_query(&json!({"gap":44.123}), &requested, None);
    assert!(matches!(off_grid, Err(reason) if reason.contains("UseLayoutRounding")));
    let half_pixel = studio.arrangement_query(
        &json!({"operation":"align_right"}),
        &[id("IntegerAnchor"), id("HalfAnchor")],
        None,
    );
    assert!(matches!(half_pixel, Err(reason) if reason.contains("UseLayoutRounding")));
    let transformed_reference = studio.arrangement_query(
        &json!({"operation":"match_width"}),
        &[id("Scaled"), a],
        None,
    );
    assert!(matches!(transformed_reference, Err(reason) if reason.contains("render transforms")));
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
    assert_eq!(first["parent"], id_layout);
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

    refresh();
    let match_items = [a, b];
    select(&match_items);
    let width = studio
        .call(
            ARRANGEMENT,
            &json!({"operation":"match_width"}),
            Permissions::default(),
        )
        .unwrap();
    assert_eq!(width["operation"], "match_width");
    assert_eq!(width["axis"], "horizontal");
    assert!(width.get("gap").is_none());
    assert_eq!(width["items"][0]["before"], width["items"][0]["after"]);
    assert_eq!(
        width["items"][1]["after"]["width"],
        width["items"][0]["before"]["width"]
    );
    for key in ["x", "y", "height"] {
        assert_eq!(
            width["items"][1]["before"][key],
            width["items"][1]["after"][key]
        );
    }
    let width_args = json!({
        "operation":"match_width","expected_model":width["model"],"expected_revision":revision()
    });
    assert_eq!(
        studio
            .arrangement_source_plan(&width_args, &match_items)
            .unwrap(),
        [Edit::SetAttribute {
            node: b,
            name: "Width".into(),
            value: "48".into()
        }],
    );
    let mut wrong_operation = width_args.clone();
    wrong_operation["operation"] = json!("align_left");
    assert!(
        studio
            .arrangement_source_plan(&wrong_operation, &match_items)
            .is_err()
    );
    let mut gap_on_width = width_args.clone();
    gap_on_width["gap"] = json!(4.0);
    assert!(
        studio
            .arrangement_source_plan(&gap_on_width, &match_items)
            .is_err()
    );
    studio.call(ARRANGEMENT_EDIT, &width_args, write).unwrap();
    refresh();
    assert_eq!(
        session.borrow().authored_source(),
        source.replace("Width=\"64\" Height=\"28\"", "Width=\"48\" Height=\"28\"")
    );
    let measured = studio
        .call(
            ARRANGEMENT,
            &json!({"operation":"match_width"}),
            Permissions::default(),
        )
        .unwrap();
    assert_eq!(measured["items"][1]["before"], width["items"][1]["after"]);
    assert_eq!(measured["edit_count"], 0);
    studio
        .call(
            "designer_undo",
            &json!({"expected_revision":revision()}),
            write,
        )
        .unwrap();
    assert_eq!(session.borrow().authored_source(), source);
    session
        .borrow_mut()
        .apply(
            "Allow subpixel placement",
            vec![Edit::SetAttribute {
                node: id_layout,
                name: "UseLayoutRounding".into(),
                value: "False".into(),
            }],
        )
        .unwrap();
    refresh();
    let fractional = studio
        .arrangement_query(&json!({"gap":44.123}), &requested, None)
        .unwrap();
    assert_eq!(fractional["gap"].as_f64(), Some(44.123));
    window.close();
}
