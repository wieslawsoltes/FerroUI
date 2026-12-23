use super::{order, DesignerSession, LayerStackDirection::*};
use ferroui_base::Visual;
use ferroui_controls::testing::{TestServices, UnitTestApplication};
use ferroui_controls::{ContentControl, Control, Window};
use ferroui_designer_core::Edit;
use ferroui_designer_rsx::project_rust;

#[test]
fn stable_levels_preserve_protected_siblings_and_never_overflow() {
    let level = |z, selected, writable| order::Level {
        z,
        selected,
        writable,
    };
    let mut tied = [
        level(0, true, true),
        level(0, false, true),
        level(0, false, true),
    ];
    assert_eq!(order::plan(&tied, Forward).unwrap(), [(1, -1)]);
    tied[1].writable = false;
    assert_eq!(order::plan(&tied, Forward).unwrap(), [(0, 1), (2, 1)]);
    tied[2].writable = false;
    assert!(order::plan(&tied, Forward).is_err());
    assert!(order::plan(&tied, Backward).unwrap().is_empty());

    let mut front = [level(i32::MAX, true, true), level(i32::MAX, false, true)];
    assert_eq!(order::plan(&front, Front).unwrap(), [(1, i32::MAX - 1)]);
    front[1].writable = false;
    assert!(order::plan(&front, Front).is_err());
    let back = [level(i32::MIN, false, true), level(i32::MIN, true, true)];
    assert_eq!(order::plan(&back, Back).unwrap(), [(0, i32::MIN + 1)]);

    let groups = [
        level(0, true, true),
        level(0, true, true),
        level(0, false, true),
    ];
    assert_eq!(order::plan(&groups, Forward).unwrap(), [(0, 1), (1, 1)]);
    let groups = [
        level(0, false, true),
        level(0, true, true),
        level(0, true, true),
    ];
    assert_eq!(order::plan(&groups, Backward).unwrap(), [(1, -1), (2, -1)]);
}

#[test]
fn stacking_changes_only_authored_z_index_in_one_undo() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let source = r#"<Canvas xmlns="https://github.com/ferroui" xmlns:v="using:FerroUI">
  <Canvas.Children>
    <Border Name="First" Width="50" Height="50"/>
    <!-- Preserve the source child order. -->
    <Border Name="Second" v:Visual.ZIndex="0" Width="50" Height="50"/>
    <Border Name="Third" Width="50" Height="50"/>
  </Canvas.Children>
</Canvas>"#;
    let (mut session, window) = stage(source);
    let ast = session.document().ast();
    let [first, second, third] =
        ["First", "Second", "Third"].map(|name| ast.find_name(name).unwrap());
    let edits = session
        .plan_layer_stacking(&[first], Forward, None)
        .unwrap();
    assert_eq!(
        edits,
        [Edit::SetAttribute {
            node: second,
            name: "v:Visual.ZIndex".into(),
            value: "-1".into(),
        }]
    );
    session.apply_layout_source("Bring Forward", edits).unwrap();
    window.update_layout();
    session.refresh_runtime_mapping();
    assert_eq!(
        session.authored_source(),
        source.replace("v:Visual.ZIndex=\"0\"", "v:Visual.ZIndex=\"-1\"")
    );
    let actual = [first, second, third].map(|id| session.preview.visual(id).unwrap());
    assert_eq!(
        Visual::sort_by_z_index(&actual),
        [actual[2].clone(), actual[0].clone(), actual[1].clone()]
    );
    session.undo().unwrap();
    assert_eq!(session.authored_source(), source);
    window.close();
}

#[test]
fn stacking_and_visibility_use_existing_rust_fields_and_keep_expressions() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let source = "fn view() -> Element { rsx! { Canvas {
        Border { name: \"First\", z_index: /* keep 🍃 */ 0i32, opacity: compute_alpha() }
        Border { name: \"Second\", z_index: 4 }
    } } }";
    let caret = source.find("rsx!").unwrap();
    let projection = project_rust(source, caret).unwrap();
    let (session, window) = stage(&projection.preview_markup().source);
    let first = session.document().ast().find_name("First").unwrap();
    let mut edits = session
        .plan_layer_stacking(&[first], Front, Some((source, &projection)))
        .unwrap();
    assert_eq!(
        edits,
        [Edit::SetAttribute {
            node: first,
            name: "ZIndex".into(),
            value: "5".into()
        }]
    );
    edits.push(Edit::SetAttribute {
        node: first,
        name: "IsVisible".into(),
        value: "False".into(),
    });
    let (edit, _) = crate::layout_source::plan_rust_layout_edit(
        session.document(),
        &projection,
        "Author layer",
        edits,
    )
    .unwrap()
    .unwrap();
    assert!(edit.authored_source.contains("z_index: /* keep 🍃 */ 5"));
    assert!(edit.authored_source.contains("is_visible: false"));
    assert!(edit.authored_source.contains("opacity: compute_alpha()"));
    assert!(edit
        .authored_source
        .contains("name: \"Second\", z_index: 4"));
    let changed = project_rust(&edit.authored_source, caret)
        .unwrap()
        .preview_markup()
        .source;
    assert!(changed.contains("ZIndex=\"5\""));
    assert!(changed.contains("IsVisible=\"false\""));
    window.close();
}

#[test]
fn layer_actions_author_a_template_in_its_definition_scope() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let source = r#"<Grid xmlns="https://github.com/ferroui" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml">
  <Grid.Resources>
    <ControlTemplate x:Key="Card" TargetType="Button">
      <Canvas Width="120" Height="80">
        <Border Name="First" Width="50" Height="40" Background="Blue" />
        <Border Name="Second" Width="50" Height="40" Background="Green" />
      </Canvas>
    </ControlTemplate>
  </Grid.Resources>
</Grid>"#;
    let (mut session, window) = stage(source);
    let ast = session.document().ast();
    let first = ast.find_name("First").unwrap();
    let definition = ast
        .elements()
        .find(|node| node.local_name() == "ControlTemplate")
        .unwrap()
        .id;
    assert!(session.plan_layer_stacking(&[first], Front, None).is_err());
    session.enter_definition_scope(definition).unwrap();
    window.update_layout();
    session.refresh_runtime_mapping();

    let model = crate::layer_authoring::inspect(&session, &[first], None).unwrap();
    assert!(model.items[0].visibility.visible);
    let front = model.edits(crate::layer_authoring::Action::Front).unwrap();
    assert!(!front.is_empty());
    crate::layer_authoring::apply(
        &mut session,
        &[first],
        crate::layer_authoring::Action::Front,
    )
    .unwrap();
    assert!(session.authored_source().contains("ZIndex="));
    session.undo().unwrap();
    assert_eq!(session.authored_source(), source);
    window.close();
}

fn stage(source: &str) -> (DesignerSession, ferroui_base::Ref<Window>) {
    let host = ContentControl::new();
    let mut session = DesignerSession::new(source, host.clone()).unwrap();
    let window = Window::new();
    window.set_width(640.0);
    window.set_height(420.0);
    window.set_content(Some(Control::boxed(host)));
    window.show();
    window.update_layout();
    session.refresh_runtime_mapping();
    (session, window)
}
