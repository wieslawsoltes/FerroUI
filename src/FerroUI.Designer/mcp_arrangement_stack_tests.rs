use super::*;
use ferroui_controls::testing::{TestServices, UnitTestApplication};
use ferroui_controls::{ContentControl, Control, Window};
use ferroui_mcp::Permissions;
use std::{cell::RefCell, rc::Rc};

#[test]
fn a_reversed_stack_reviews_visual_gaps_and_edits_only_qualified_spacing() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let source = r#"<StackPanel xmlns="https://github.com/ferroui" xmlns:c="using:FerroUI.Controls">
  <ReversibleStackPanel Name="Tiles" Width="220" Height="56" Orientation="Horizontal"
                        ReverseOrder="True" c:StackPanel.Spacing="12">
    <Border Name="A" Width="24" Height="24" Margin="2,0" />
    <Border Name="Invisible" Width="120" Height="24" IsVisible="False" />
    <Border Name="B" Width="24" Height="24" Margin="2,0" />
    <Border Name="C" Width="24" Height="24" Margin="2,0" />
  </ReversibleStackPanel>
  <StackPanel Name="Auto" Height="56">
    <Border Name="AutoA" Width="22" Height="15" />
    <Border Name="AutoB" Width="22" Height="15" />
  </StackPanel>
  <StackPanel Name="Bound" Width="180" Height="56" Spacing="{Binding PreferredGap}">
    <Border Name="BoundA" Height="15" />
    <Border Name="BoundB" Height="15" />
  </StackPanel>
  <StackPanel Name="Uneven" Width="180" Height="76" Spacing="8">
    <Border Name="UnevenA" Height="15" />
    <Border Name="UnevenB" Height="15" />
    <Border Name="UnevenC" Height="15" Margin="0,3" />
  </StackPanel>
</StackPanel>"#;
    let host = ContentControl::new();
    let session = Rc::new(RefCell::new(
        DesignerSession::new(source, host.clone()).unwrap(),
    ));
    let window = open(host);
    let refresh = || {
        window.update_layout();
        session.borrow_mut().refresh_runtime_mapping();
    };
    refresh();

    let studio = DesignerMcp::new(&session);
    let id = |name| session.borrow().document().ast().find_name(name).unwrap();
    let selected = [id("A"), id("B"), id("C")];
    let revision = || session.borrow().document().revision();
    let owner = id("Tiles");
    let inspected = studio
        .arrangement_query(&json!({}), &selected, None)
        .unwrap();
    assert_eq!(inspected["layout"], "stack");
    assert_eq!(inspected["axis"], "horizontal");
    assert_eq!(inspected["parent"], owner);
    assert_eq!(inspected["gap"].as_f64(), Some(16.0));
    assert_eq!(inspected["spacing"].as_f64(), Some(12.0));
    assert_eq!(inspected["gaps"], json!([16.0, 16.0]));
    assert_eq!(inspected["edit_count"], 0);
    for (item, expected) in inspected["items"]
        .as_array()
        .unwrap()
        .iter()
        .zip(selected.iter().rev())
    {
        assert_eq!(item["node"], *expected);
        assert_eq!(item["before"], item["after"]);
    }
    assert!(
        matches!(studio.arrangement_query(&json!({}), &selected[..2], None), Err(reason) if reason.contains("every visible"))
    );
    assert!(
        matches!(studio.arrangement_query(&json!({"operation":"align_left"}), &selected, None), Err(reason) if reason.contains("Stack groups support Equal Gaps"))
    );
    for (members, reason) in [
        (vec![id("AutoA"), id("AutoB")], "fixed measured"),
        (vec![id("BoundA"), id("BoundB")], "Spacing"),
        (
            vec![id("UnevenA"), id("UnevenB"), id("UnevenC")],
            "Current item gaps differ",
        ),
    ] {
        assert!(
            matches!(studio.arrangement_query(&json!({"gap":8}), &members, None), Err(actual) if actual.contains(reason))
        );
    }

    session.borrow_mut().select(selected);
    let initial_revision = revision();
    let write = Permissions {
        allow_property_writes: true,
        ..Default::default()
    };
    studio
        .call(
            ARRANGEMENT_EDIT,
            &json!({
                "expected_model":inspected["model"],"expected_revision":initial_revision
            }),
            write,
        )
        .unwrap();
    assert_eq!(revision(), initial_revision);

    let closed = studio
        .arrangement_query(&json!({"gap":0}), &selected, None)
        .unwrap();
    assert_eq!(closed["spacing"].as_f64(), Some(-4.0));
    assert_eq!(closed["edit_count"], 1);
    let args = json!({"gap":0,"expected_model":closed["model"],"expected_revision":revision()});
    assert_eq!(
        studio.arrangement_source_plan(&args, &selected).unwrap(),
        [Edit::SetAttribute {
            node: owner,
            name: "c:StackPanel.Spacing".into(),
            value: "-4".into()
        }],
    );
    studio.call(ARRANGEMENT_EDIT, &args, write).unwrap();
    refresh();
    let rendered = studio
        .arrangement_query(&json!({}), &selected, None)
        .unwrap();
    for (planned, measured) in closed["items"]
        .as_array()
        .unwrap()
        .iter()
        .zip(rendered["items"].as_array().unwrap())
    {
        assert_eq!(planned["after"], measured["before"]);
    }
    assert_eq!(session.borrow().selection(), &selected);
    assert_eq!(
        session.borrow().authored_source(),
        source.replace("c:StackPanel.Spacing=\"12\"", "c:StackPanel.Spacing=\"-4\"")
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
fn a_projected_stack_rejects_an_omitted_dynamic_rust_child() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let source = r#"rsx! {
        StackPanel { width: 220.0, height: 80.0, spacing: 8.0,
            Border { name: "One", height: 20.0 }
            { additional_row() }
            Border { name: "Two", height: 20.0 }
        }
    }"#;
    let projection = ferroui_designer_rsx::project_rust(source, 0).unwrap();
    assert!(projection.nodes[0].has_dynamic_children());
    let host = ContentControl::new();
    let session = Rc::new(RefCell::new(
        DesignerSession::new(projection.xaml(), host.clone()).unwrap(),
    ));
    let window = open(host);
    window.update_layout();
    session.borrow_mut().refresh_runtime_mapping();
    let selected =
        ["One", "Two"].map(|name| session.borrow().document().ast().find_name(name).unwrap());
    let studio = DesignerMcp::new(&session);
    assert!(matches!(
        studio.arrangement_query(&json!({"gap":16}), &selected, Some((source, &projection))),
        Err(reason) if reason.contains("dynamic Rust children")
    ));
    window.close();
}

fn open(host: ferroui_base::Ref<ContentControl>) -> ferroui_base::Ref<Window> {
    let window = Window::new();
    window.set_width(460.0);
    window.set_height(350.0);
    window.set_content(Some(Control::boxed(host)));
    window.show();
    window
}
