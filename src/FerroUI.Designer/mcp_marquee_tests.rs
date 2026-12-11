use super::*;
use crate::mcp::DesignerMcp;
use ferroui_controls::testing::{TestServices, UnitTestApplication};
use ferroui_controls::{ContentControl, Control, Window};
use ferroui_mcp::{Permissions, UiToolProvider};
use std::{cell::RefCell, rc::Rc};

#[test]
fn marquee_queries_current_artboard_without_changing_the_selection() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let source = r#"<Canvas xmlns="https://github.com/ferroui" Width="400" Height="240">
  <Border Name="First" Canvas.Left="20" Canvas.Top="20" Width="80" Height="40"/>
  <Border Name="Second" Canvas.Left="120" Canvas.Top="20" Width="80" Height="40"/>
  <Border Name="Third" Canvas.Left="220" Canvas.Top="20" Width="80" Height="40"/>
  <Border Name="Hidden" IsVisible="False" Canvas.Left="80" Canvas.Top="20" Width="32" Height="32"/>
  <Border Name="Empty" Canvas.Left="100" Canvas.Top="20" Width="0" Height="40"/>
</Canvas>"#;
    let host = ContentControl::new();
    let session = Rc::new(RefCell::new(
        DesignerSession::new(source, host.clone()).unwrap(),
    ));
    let window = Window::new();
    window.set_width(400.0);
    window.set_height(240.0);
    window.set_content(Some(Control::boxed(host)));
    window.show();
    window.update_layout();
    session.borrow_mut().refresh_runtime_mapping();
    let [first, second, third] = ["First", "Second", "Third"]
        .map(|name| session.borrow().document().ast().find_name(name).unwrap());
    session.borrow_mut().select([third]);
    let studio = DesignerMcp::new(&session);
    let query = |mode: &str, from: f64, to: f64, initial: &[NodeId]| {
        studio.call(
            NAME,
            &json!({"start":{"x":from,"y":0},"end":{"x":to,"y":80},"mode":mode,"initial":initial}),
            Permissions::default(),
        )
    };
    assert_eq!(
        query("replace", 50.0, 110.0, &[]).unwrap()["nodes"],
        json!([])
    );
    assert_eq!(
        query("replace", 110.0, 50.0, &[]).unwrap()["nodes"],
        json!([first])
    );
    assert_eq!(
        query("add", 0.0, 210.0, &[third]).unwrap()["nodes"],
        json!([third, first, second])
    );
    assert_eq!(
        query("toggle", 0.0, 210.0, &[second, third]).unwrap()["nodes"],
        json!([third, first])
    );
    assert_eq!(
        query("subtract", 0.0, 210.0, &[third, first, second]).unwrap()["nodes"],
        json!([third])
    );
    assert!(query("add", 0.0, 210.0, &[third, third]).is_err());
    session
        .borrow_mut()
        .set_layers_locked(&[second], true)
        .unwrap();
    session
        .borrow_mut()
        .set_layers_hidden(&[third], true)
        .unwrap();
    let generation = session.borrow().generation();
    let selected = session.borrow().selection().to_vec();
    assert_eq!(
        query("replace", 410.0, -1.0, &[]).unwrap()["nodes"],
        json!([first])
    );
    assert_eq!(session.borrow().selection(), selected);
    assert_eq!(session.borrow().generation(), generation);
    assert_eq!(session.borrow().authored_source(), source);
    window.close();
}
