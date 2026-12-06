use super::*;
use crate::mcp::DesignerMcp;
use ferroui_controls::testing::{TestServices, UnitTestApplication};
use ferroui_controls::{ContentControl, Control, Window};
use ferroui_mcp::{Permissions, UiToolProvider};
use std::{cell::RefCell, rc::Rc};

#[test]
fn grid_canvas_track_resizes_in_artboard_units_and_honors_lock_and_revision() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let source = r#"<Canvas xmlns="https://github.com/ferroui" Width="540" Height="360" UseLayoutRounding="False">
  <Grid Name="Tracks" Canvas.Left="20" Canvas.Top="30" Width="140" Height="96" RowDefinitions="26,70" ColumnDefinitions="40,100" RenderTransform="scale(2)">
    <Border Name="Cell" Grid.Row="1" />
  </Grid>
</Canvas>"#;
    let host = ContentControl::new();
    let session = Rc::new(RefCell::new(
        DesignerSession::new(source, host.clone()).unwrap(),
    ));
    let window = Window::new();
    window.set_width(600.0);
    window.set_height(420.0);
    window.set_content(Some(Control::boxed(host)));
    window.show();
    window.update_layout();
    session.borrow_mut().refresh_runtime_mapping();
    let studio = DesignerMcp::new(&session);
    let query = {
        let session = session.borrow();
        json!({"node":session.document().ast().find_name("Cell").unwrap()})
    };
    let model = studio
        .call("designer_grid_tracks", &query, Permissions::default())
        .unwrap();
    let geometry = &model["geometry"];
    assert_eq!(geometry["lines"].as_array().unwrap().len(), 4);
    assert_eq!(geometry["labels"].as_array().unwrap().len(), 4);
    let row_handle = |model: &Value| {
        model["geometry"]["handles"]
            .as_array()
            .unwrap()
            .iter()
            .find(|handle| handle["axis"] == "rows" && handle["index"] == 0)
            .unwrap()
            .clone()
    };
    let row = row_handle(&model);
    assert_eq!(row["value"].as_f64(), Some(26.0));
    assert_eq!(row["vector"]["x"].as_f64(), Some(0.0));
    assert_eq!(row["vector"]["y"].as_f64(), Some(2.0));
    assert!(row["disabledReason"].is_null());
    let panel = model["panel"].as_u64().unwrap();
    let revision = session.borrow().document().revision();
    let resize = json!({"action":"resize","panel":panel,"axis":"rows","index":0,
        "delta":{"x":0,"y":20},"expected_revision":revision});
    let write = Permissions {
        allow_property_writes: true,
        ..Permissions::default()
    };
    assert!(
        studio
            .call("designer_grid_track_edit", &resize, Permissions::default())
            .is_err()
    );
    session
        .borrow_mut()
        .set_layers_locked(&[panel], true)
        .unwrap();
    let locked = studio
        .call("designer_grid_tracks", &query, Permissions::default())
        .unwrap();
    assert_eq!(locked["writable"], false);
    assert_eq!(locked["batchEditable"], true);
    assert!(row_handle(&locked)["disabledReason"].is_string());
    let exact = json!({"action":"set","panel":panel,"axis":"rows","index":0,"length":"50","expected_revision":revision});
    let batch = json!({"action":"set_batch","panel":panel,"tracks":[
        {"axis":"rows","index":0,"length":"50"},{"axis":"columns","index":0,"length":"2*"}],"expected_revision":revision});
    for request in [&exact, &batch] {
        assert!(
            studio
                .call("designer_grid_track_edit", request, write)
                .is_err()
        );
    }
    assert!(
        studio
            .call("designer_grid_track_edit", &resize, write)
            .is_err()
    );
    assert_eq!(session.borrow().document().source(), source);
    session
        .borrow_mut()
        .set_layers_locked(&[panel], false)
        .unwrap();
    studio
        .call("designer_grid_track_edit", &resize, write)
        .unwrap();
    assert_eq!(
        session.borrow().document().source(),
        source.replace("26,70", "36,70")
    );
    assert!(
        studio
            .call("designer_grid_track_edit", &resize, write)
            .is_err()
    );
    let current = session.borrow().document().revision();
    studio
        .call(
            "designer_undo",
            &json!({"expected_revision":current}),
            write,
        )
        .unwrap();
    assert_eq!(session.borrow().document().source(), source);
    let cell = session.borrow().document().ast().find_name("Cell").unwrap();
    let current = session.borrow().document().revision();
    let reorder = json!({"action":"reorder","panel":panel,"axis":"rows","start":0,"count":1,"destination":1,"expected_revision":current});
    let report = studio
        .call("designer_grid_tracks", &query, Permissions::default())
        .unwrap();
    assert_eq!(report["reorderEditable"], true);
    session
        .borrow_mut()
        .set_layers_locked(&[cell], true)
        .unwrap();
    assert!(
        studio
            .call("designer_grid_track_edit", &reorder, write)
            .is_err()
    );
    session
        .borrow_mut()
        .set_layers_locked(&[cell], false)
        .unwrap();
    studio
        .call("designer_grid_track_edit", &reorder, write)
        .unwrap();
    assert_eq!(
        session.borrow().authored_source(),
        source
            .replace("26,70", "70,26")
            .replace("Grid.Row=\"1\"", "Grid.Row=\"0\"")
    );
    assert!(
        studio
            .call("designer_grid_track_edit", &reorder, write)
            .is_err()
    );
    let current = session.borrow().document().revision();
    studio
        .call(
            "designer_undo",
            &json!({"expected_revision":current}),
            write,
        )
        .unwrap();
    assert_eq!(session.borrow().authored_source(), source);
    window.close();
}

#[test]
fn native_rust_grid_batch_materializes_both_implicit_definition_setters_in_one_undo() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let source = r#"fn before() {}
rsx! { Grid { name: "Layout",
    // Keep authorship outside the two new properties.
    Button { content: "Next" },
} }
fn after() {}"#;
    let host = ContentControl::new();
    let session = Rc::new(RefCell::new(
        DesignerSession::with_rust_source(source, host.clone(), "file:///GridTracks.rs".into())
            .unwrap(),
    ));
    let window = Window::new();
    window.set_width(600.0);
    window.set_height(420.0);
    window.set_content(Some(Control::boxed(host)));
    window.show();
    window.update_layout();
    session.borrow_mut().refresh_runtime_mapping();
    let studio = DesignerMcp::new(&session);
    let (panel, revision) = {
        let session = session.borrow();
        (
            session.document().ast().find_name("Layout").unwrap(),
            session.document().revision(),
        )
    };
    let write = Permissions {
        allow_property_writes: true,
        ..Default::default()
    };
    let mut batch = json!({"action":"set_batch","panel":panel,"tracks":[
        {"axis":"rows","index":0,"length":"24"},{"axis":"columns","index":0,"length":"2*"}],"expected_revision":revision});
    studio
        .call("designer_grid_track_edit", &batch, write)
        .unwrap();
    {
        let session = session.borrow();
        let edited = session.authored_source();
        assert!(edited.contains("row_definitions: \"24\""));
        assert!(edited.contains("column_definitions: \"2*\""));
        for unchanged in [
            "fn before() {}",
            "// Keep authorship outside the two new properties.",
            "fn after() {}",
        ] {
            assert!(edited.contains(unchanged));
        }
    }
    assert!(
        studio
            .call("designer_grid_track_edit", &batch, write)
            .is_err()
    );
    let current = session.borrow().document().revision();
    batch["expected_revision"] = json!(current);
    studio
        .call("designer_grid_track_edit", &batch, write)
        .unwrap();
    assert_eq!(session.borrow().document().revision(), current);
    studio
        .call(
            "designer_undo",
            &json!({"expected_revision":current}),
            write,
        )
        .unwrap();
    assert_eq!(session.borrow().authored_source(), source);
    window.close();
}
