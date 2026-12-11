use super::*;
use crate::NodeId;
use ferroui_base::Ref;
use ferroui_controls::testing::{TestServices, UnitTestApplication};
use ferroui_controls::{ContentControl, Control, Window};
use ferroui_mcp::Permissions;
use std::{cell::RefCell, rc::Rc};

struct Fixture {
    window: Ref<Window>,
    session: Rc<RefCell<DesignerSession>>,
    mcp: DesignerMcp,
}

impl Fixture {
    fn new(source: &str, rust: bool) -> Self {
        let host = ContentControl::new();
        let session = if rust {
            DesignerSession::with_rust_source(source, host.clone(), "file:///GridView.rs".into())
        } else {
            DesignerSession::new(source, host.clone())
        }
        .unwrap();
        let window = Window::new();
        window.set_width(600.0);
        window.set_height(420.0);
        window.set_content(Some(Control::boxed(host)));
        window.show();
        window.update_layout();
        let session = Rc::new(RefCell::new(session));
        session.borrow_mut().refresh_runtime_mapping();
        let mcp = DesignerMcp::new(&session);
        Self {
            window,
            session,
            mcp,
        }
    }

    fn id(&self, name: &str) -> NodeId {
        self.session
            .borrow()
            .document()
            .ast()
            .find_name(name)
            .unwrap()
    }

    fn query(&self, name: &str) -> Value {
        self.mcp
            .call(
                GRID_CELL,
                &json!({"node":self.id(name)}),
                Permissions::default(),
            )
            .unwrap()
    }

    fn request(&self, name: &str) -> Value {
        json!({"panel":self.id("Layout"),"node":self.id(name),"row":0,"column":0,
            "rowSpan":2,"columnSpan":2,"expected_revision":self.session.borrow().document().revision()})
    }

    fn write(&self, name: &str, args: &Value) -> Result<Value, String> {
        self.mcp.call(
            name,
            args,
            Permissions {
                allow_property_writes: true,
                ..Default::default()
            },
        )
    }

    fn undo(&self) {
        let revision = self.session.borrow().document().revision();
        self.write("designer_undo", &json!({"expected_revision":revision}))
            .unwrap();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.window.close();
    }
}

#[test]
fn grid_cell_uses_measured_native_layout_and_validates_an_atomic_xaml_edit() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let source = r#"<Canvas xmlns="https://github.com/ferroui" Width="600" Height="420" UseLayoutRounding="False">
  <Grid Name="Layout" Canvas.Left="20" Canvas.Top="30" Width="140" Height="120" Padding="7,9,0,0"
        RowDefinitions="26,70" ColumnDefinitions="40,65" RowSpacing="6" ColumnSpacing="8"
        RenderTransformOrigin="0,0" RenderTransform="scale(2)">
    <Grid.Styles><Style Selector="Border.styled"><Setter Property="Grid.Row" Value="1" /></Style></Grid.Styles>
    <Border Name="Target" Classes="styled"><TextBlock Name="Nested" /></Border>
    <Border Name="Bound" Grid.Row="{Binding CurrentRow}" />
    <Border Name="Clipped" Grid.Row="1" Grid.RowSpan="8" />
  </Grid>
</Canvas>"#;
    let fixture = Fixture::new(source, false);
    let model = fixture.query("Target");
    assert_eq!(
        model["cell"],
        json!({"row":1,"column":0,"rowSpan":1,"columnSpan":1})
    );
    assert_eq!(model["writable"], true);
    let geometry = &model["geometry"];
    assert_eq!(geometry["rowGap"].as_f64(), Some(6.0));
    assert_eq!(geometry["columnGap"].as_f64(), Some(8.0));
    assert_eq!(geometry["origin"]["x"].as_f64(), Some(34.0));
    assert_eq!(geometry["origin"]["y"].as_f64(), Some(48.0));
    assert_eq!(geometry["columnUnit"]["x"].as_f64(), Some(2.0));
    assert_eq!(geometry["rowUnit"]["y"].as_f64(), Some(2.0));
    let corner_x = |corner: usize| geometry["occupied"][corner]["x"].as_f64().unwrap();
    assert_eq!(corner_x(1) - corner_x(0), 80.0);
    assert!(fixture.query("Nested").is_null());
    assert_eq!(fixture.query("Bound")["writable"], false);
    assert!(
        fixture
            .write(GRID_CELL_EDIT, &fixture.request("Bound"))
            .is_err()
    );
    let request = fixture.request("Target");
    let mut same = request.clone();
    same["row"] = json!(1);
    same["rowSpan"] = json!(1);
    same["columnSpan"] = json!(1);
    fixture.write(GRID_CELL_EDIT, &same).unwrap();
    assert_eq!(
        fixture.request("Target")["expected_revision"],
        request["expected_revision"]
    );
    same["column"] = json!(1);
    assert_eq!(
        fixture.mcp.grid_cell_source_plan(&same).unwrap(),
        [Edit::SetAttribute {
            node: fixture.id("Target"),
            name: "Grid.Column".into(),
            value: "1".into(),
        }]
    );
    let mut clipped = fixture.request("Clipped");
    clipped["rowSpan"] = json!(1);
    clipped["columnSpan"] = json!(1);
    assert_eq!(
        fixture.mcp.grid_cell_source_plan(&clipped).unwrap(),
        [
            Edit::SetAttribute {
                node: fixture.id("Clipped"),
                name: "Grid.Row".into(),
                value: "0".into()
            },
            Edit::SetAttribute {
                node: fixture.id("Clipped"),
                name: "Grid.RowSpan".into(),
                value: "1".into()
            },
        ]
    );
    let mut invalid = request.clone();
    invalid["rowSpan"] = json!(3);
    assert!(fixture.write(GRID_CELL_EDIT, &invalid).is_err());
    let target = fixture.id("Target");
    fixture
        .session
        .borrow_mut()
        .set_layers_locked(&[target], true)
        .unwrap();
    assert!(fixture.write(GRID_CELL_EDIT, &request).is_err());
    fixture
        .session
        .borrow_mut()
        .set_layers_locked(&[target], false)
        .unwrap();
    assert_eq!(fixture.session.borrow().authored_source(), source);
    fixture.write(GRID_CELL_EDIT, &request).unwrap();
    {
        let session = fixture.session.borrow();
        let target = session.document().ast().node(target).unwrap();
        assert_eq!(target.attribute("Grid.Row"), Some("0"));
        assert_eq!(target.attribute("Grid.Column"), None);
        assert_eq!(target.attribute("Grid.RowSpan"), Some("2"));
        assert_eq!(target.attribute("Grid.ColumnSpan"), Some("2"));
    }
    assert!(fixture.write(GRID_CELL_EDIT, &request).is_err());
    fixture.undo();
    assert_eq!(fixture.session.borrow().authored_source(), source);
}

#[test]
fn grid_cell_combines_missing_rust_literals_and_keeps_computed_siblings_and_comments() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let source = r#"fn before() {}
rsx! { Grid { name: "Layout", row_definitions: "26,70", column_definitions: "40,65",
    Button { name: "Target", grid_row(/* keep this */ 1), content("Next") },
    Button { name: "Computed", grid_row: calculate_row(), content("Computed") },
    { dynamic_child() },
} }
fn after() {}"#;
    let fixture = Fixture::new(source, true);
    assert_eq!(fixture.query("Target")["writable"], true);
    assert_eq!(fixture.query("Computed")["writable"], false);
    assert!(
        fixture
            .write(GRID_CELL_EDIT, &fixture.request("Computed"))
            .is_err()
    );
    fixture
        .write(GRID_CELL_EDIT, &fixture.request("Target"))
        .unwrap();
    {
        let session = fixture.session.borrow();
        let edited = session.authored_source();
        assert!(edited.contains("grid_row(/* keep this */ 0)"));
        assert!(!edited.contains("Grid.column: 0"));
        assert!(edited.contains("Grid.row_span: 2"));
        assert!(edited.contains("Grid.column_span: 2"));
        for unchanged in [
            "fn before() {}",
            "grid_row: calculate_row()",
            "{ dynamic_child() }",
            "fn after() {}",
        ] {
            assert!(edited.contains(unchanged));
        }
    }
    fixture.undo();
    assert_eq!(fixture.session.borrow().authored_source(), source);
}
