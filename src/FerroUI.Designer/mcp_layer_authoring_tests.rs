use super::*;
use ferroui_controls::testing::{TestServices, UnitTestApplication};
use ferroui_controls::{ContentControl, Control, Window};
use ferroui_mcp::Permissions;
use std::{cell::RefCell, rc::Rc};

#[test]
fn layer_authoring_checks_native_geometry_and_preview_state_before_one_source_edit() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let source = r##"<Canvas xmlns="https://github.com/ferroui" ClipToBounds="True" Width="160" Height="100">
  <Border Name="Target" Width="80" Height="60" Canvas.Left="-20" Background="#113355" />
  <Border Name="Cover" Width="80" Height="60" ZIndex="1" Background="#557799" />
</Canvas>"##;
    let host = ContentControl::new();
    let session = Rc::new(RefCell::new(
        DesignerSession::new(source, host.clone()).unwrap(),
    ));
    let window = Window::new();
    window.set_width(640.0);
    window.set_height(420.0);
    window.set_content(Some(Control::boxed(host)));
    window.show();
    window.update_layout();
    session.borrow_mut().refresh_runtime_mapping();
    let target = session
        .borrow()
        .document()
        .ast()
        .find_name("Target")
        .unwrap();
    session.borrow_mut().select([target]);

    let provider = DesignerMcp::new(&session);
    let read = || {
        provider
            .call(LAYER_AUTHORING, &json!({}), Permissions::default())
            .unwrap()
    };
    let before = read();
    assert_eq!(before["items"][0]["visibility"]["visible"], true);
    assert_eq!(before["items"][0]["clipped"], true);
    assert_eq!(before["items"][0]["obscured"], true);
    assert_eq!(session.borrow().authored_source(), source);

    session
        .borrow_mut()
        .set_layers_hidden(&[target], true)
        .unwrap();
    let masked = read();
    assert_eq!(masked["items"][0]["visibility"]["visible"], true);
    assert_eq!(masked["items"][0]["design"]["hidden"], true);
    assert_ne!(before["model"], masked["model"]);
    assert_eq!(session.borrow().authored_source(), source);
    session
        .borrow_mut()
        .set_layers_hidden(&[target], false)
        .unwrap();

    let edit = |model: Value| {
        provider.call(LAYER_AUTHORING_EDIT, &json!({
            "action":"hide", "expected_model":model["model"], "expected_revision":model["revision"],
        }), Permissions { allow_property_writes: true, ..Default::default() })
    };
    assert!(edit(before).is_err());
    edit(read()).unwrap();
    window.update_layout();
    session.borrow_mut().refresh_runtime_mapping();
    let hidden = read();
    assert_eq!(hidden["items"][0]["visibility"]["visible"], false);
    assert_eq!(hidden["items"][0]["design"]["hidden"], false);
    assert_eq!(session.borrow().selection(), &[target]);
    session.borrow_mut().undo().unwrap();
    assert_eq!(session.borrow().authored_source(), source);
    window.close();
}
