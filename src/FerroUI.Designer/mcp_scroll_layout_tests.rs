use super::*;
use crate::mcp::DesignerMcp;
use ferroui_base::Vector;
use ferroui_controls::testing::{
    TestServices, UnitTestApplication, create_split_view_list_box_theme,
};
use ferroui_controls::{ContentControl, Control, ScrollViewer, StackPanel, Window};
use ferroui_mcp::{Permissions, UiToolProvider};
use std::{cell::RefCell, rc::Rc};

#[test]
fn scroll_layout_reports_the_nearest_measured_owner_without_editing() {
    let _app = UnitTestApplication::start(
        TestServices::styled_window().with_theme(create_split_view_list_box_theme),
    );
    let source = r#"<StackPanel xmlns="https://github.com/ferroui">
  <Border Name="Outside" Height="12" />
  <ScrollViewer Name="Outer" Width="260" Height="155"
                VerticalScrollBarVisibility="Hidden">
    <StackPanel Name="OuterContent">
      <Border Name="Header" Height="100" />
      <ScrollViewer Name="Inner" Width="150" Height="80"
                    HorizontalScrollBarVisibility="Disabled" VerticalScrollBarVisibility="Hidden">
        <Border Name="Leaf" Width="145" Height="260" />
      </ScrollViewer>
    </StackPanel>
  </ScrollViewer>
  <ScrollViewer Name="Custom" Width="180" Height="40">
    <ScrollViewer.Template>
      <ControlTemplate>
        <ContentPresenter Name="PART_ContentPresenter" Content="{TemplateBinding Content}" />
      </ControlTemplate>
    </ScrollViewer.Template>
    <Border Height="22" />
  </ScrollViewer>
</StackPanel>"#;
    let host = ContentControl::new();
    let session = Rc::new(RefCell::new(
        DesignerSession::new(source, host.clone()).unwrap(),
    ));
    let window = Window::new();
    window.set_width(420.0);
    window.set_height(340.0);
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
            .call(SCROLL_LAYOUT, &json!({"node":node}), Permissions::default())
            .unwrap()
    };
    let outside = id("Outside");
    session.borrow_mut().select([outside]);
    let revision = session.borrow().document().revision();
    assert!(query(outside).is_null());
    let outer = query(id("Header"));
    assert_eq!(outer["owner"], id("Outer"));

    let leaf = id("Leaf");
    let inner = id("Inner");
    let mut model = query(leaf);
    assert_eq!(model["node"], leaf);
    assert_eq!(model["owner"], inner);
    assert_eq!(model["name"], "Inner");
    assert_eq!(model["units"], "pixels");
    assert!(model["viewportBounds"]["height"].as_f64().unwrap() > 0.0);
    let horizontal = &model["axes"][0];
    assert_eq!(horizontal["axis"], "horizontal");
    assert_eq!(horizontal["policy"], "Disabled");
    let vertical = &model["axes"][1];
    assert_eq!(vertical["axis"], "vertical");
    assert_eq!(vertical["policy"], "Hidden");
    let viewport = vertical["viewport"].as_f64().unwrap();
    let extent = vertical["extent"].as_f64().unwrap();
    assert!(viewport > 0.0 && extent > viewport);
    assert_eq!(vertical["overflow"].as_f64(), Some(extent - viewport));
    assert!((vertical["visibleFraction"].as_f64().unwrap() - viewport / extent).abs() < 1e-8);
    model["node"] = json!(inner);
    assert_eq!(query(inner), model);

    let custom = query(id("Custom"));
    assert_eq!(custom["units"], "native");
    assert!(custom.get("viewportBounds").is_none());

    let viewer = session
        .borrow()
        .preview
        .visual(inner)
        .unwrap()
        .cast::<ScrollViewer>()
        .unwrap();
    viewer.set_offset(Vector::new(0.0, 40.0));
    refresh();
    let scrolled = query(leaf);
    let vertical = &scrolled["axes"][1];
    assert_eq!(vertical["offset"].as_f64(), Some(40.0));
    assert!((vertical["startFraction"].as_f64().unwrap() - 40.0 / extent).abs() < 1e-8);
    assert_eq!(session.borrow().selection(), &[outside]);
    assert_eq!(session.borrow().document().revision(), revision);
    assert_eq!(session.borrow().authored_source(), source);

    let parent = session
        .borrow()
        .preview
        .visual(id("OuterContent"))
        .unwrap()
        .cast::<StackPanel>()
        .unwrap();
    let header = session
        .borrow()
        .preview
        .visual(id("Header"))
        .unwrap()
        .cast::<Control>()
        .unwrap();
    assert!(parent.children().remove(&header));
    let generated = ScrollViewer::new();
    generated.set_height(55.0);
    generated.set_content(Some(Control::boxed(header)));
    parent
        .children()
        .insert(0, generated.clone().upcast::<Control>());
    refresh();
    let header = session.borrow().preview.visual(id("Header")).unwrap();
    assert_eq!(
        header.find_ancestor_of_type::<ScrollViewer>(false),
        Some(generated)
    );
    assert!(query(id("Header")).is_null());
    window.close();
}
