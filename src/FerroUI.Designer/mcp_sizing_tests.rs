use super::*;
use ferroui_controls::testing::{TestServices, UnitTestApplication};
use ferroui_controls::{ContentControl, Control, Window};
use ferroui_mcp::Permissions;
use std::{cell::RefCell, rc::Rc};

#[test]
fn sizing_uses_native_grid_and_stack_allocations_without_replacing_expressions() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let source = r#"<StackPanel xmlns="https://github.com/ferroui" xmlns:l="using:FerroUI.Layout" Width="440" Height="260">
  <Grid Name="Slot" Width="400" Height="90">
    <Border Name="Card" l:Layoutable.Width="140" MinWidth="80" l:Layoutable.MaxWidth="220" HorizontalAlignment="Left">
      <Border Width="96" Height="40" />
    </Border>
    <Border Name="Bound" Width="{Binding PreferredWidth}" />
    <Border Name="Object"><l:Layoutable.Width>80</l:Layoutable.Width></Border>
  </Grid>
  <Border Name="Flow" Height="32" />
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
    let refresh = || {
        window.update_layout();
        session.borrow_mut().refresh_runtime_mapping();
    };
    refresh();
    let studio = DesignerMcp::new(&session);
    let id = |name| session.borrow().document().ast().find_name(name).unwrap();
    let query = |node| {
        studio
            .call(SIZING, &json!({"node":node}), Permissions::default())
            .unwrap()
    };
    let write = Permissions {
        allow_property_writes: true,
        ..Default::default()
    };
    let revision = || session.borrow().document().revision();
    let apply = |mode: &str| {
        studio.call(SIZING_EDIT, &json!({"node":id("Card"),"axis":"width","action":"set_mode","mode":mode,"expected_revision":revision()}), write)
    };
    let card = query(id("Card"));
    let width = &card["axes"][0];
    assert_eq!(width["behavior"], "grid_slot");
    assert_eq!(width["effective"]["size"].as_f64(), Some(140.0));
    assert_eq!(width["authored"]["size"], "140");
    assert_eq!(width["supports"]["fill"]["enabled"], true);
    assert_eq!(
        query(id("Bound"))["axes"][0]["supports"]["fixed"]["enabled"],
        false
    );
    assert_eq!(
        query(id("Object"))["axes"][0]["supports"]["fixed"]["enabled"],
        false
    );
    assert_eq!(query(id("Flow"))["axes"][1]["behavior"], "stack_main");
    assert_eq!(
        query(id("Flow"))["axes"][1]["supports"]["fill"]["enabled"],
        false
    );
    let invalid = json!({"node":id("Card"),"axis":"width","action":"set_limit","limit":"min","value":300,"expected_revision":revision()});
    assert!(studio.call(SIZING_EDIT, &invalid, write).is_err());
    let reset = json!({"node":id("Card"),"axis":"width","action":"set_limit","limit":"max","value":null,"expected_revision":revision()});
    assert_eq!(
        studio.sizing_source_plan(&reset).unwrap(),
        [Edit::RemoveAttribute {
            node: id("Card"),
            name: "l:Layoutable.MaxWidth".into()
        }]
    );
    apply("fit_content").unwrap();
    refresh();
    let fitted = source.replace("Width=\"140\"", "Width=\"NaN\"");
    assert_eq!(session.borrow().authored_source(), fitted);
    assert_eq!(query(id("Card"))["axes"][0]["actual"].as_f64(), Some(96.0));
    apply("fill").unwrap();
    refresh();
    assert_eq!(query(id("Card"))["axes"][0]["actual"].as_f64(), Some(220.0));
    studio
        .call(
            "designer_undo",
            &json!({"expected_revision":revision()}),
            write,
        )
        .unwrap();
    assert_eq!(session.borrow().authored_source(), fitted);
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
