//! The bindings of the Fluent dock theme follow the models without the tables of types
//! (`ferroui-base/type-tables` off, which these tests are built without; #1549, item 2): the
//! active tool of a tool dock (`ToolControl.xaml`, `DataContext="{Binding ActiveDockable}"`) and
//! the pinned dock of a root dock (`PinnedDockControl.xaml`, `Content="{Binding PinnedDock}"`).
use crate::DockFluentTheme;
use ferrodock_ferro::controls::{DockableControl, PinnedDockControl, ToolControl};
use ferrodock_ferro::model_projection::to_dockable_value;
use ferrodock_model::{
    collections::ListHandle,
    controls::{ITool, IToolDock},
    core::IDockable,
};
use ferrodock_model_reactiveui::controls::{RootDock, Tool, ToolDock};
use ferrodock_model_reactiveui::Factory;
use ferroui_base::{
    data::core::{ValueType, ValueTypes},
    threading::CancellationToken,
    BoxedValue, Ref,
};
use ferroui_controls::{AppBuilder, Application, Control, ContentControl, Window};
use ferroui_headless::{
    FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions, FerroTestApplicationAttribute,
    FerroTestAssembly, HeadlessUnitTestSession,
};
use std::rc::Rc;

fn build() -> AppBuilder {
    AppBuilder::configure::<Application>().use_headless(FerroHeadlessPlatformOptions::default())
}
const ASSEMBLY: FerroTestAssembly = FerroTestAssembly {
    name: "dock-fluent-bindings-without-type-tables",
    test_application: Some(FerroTestApplicationAttribute::new(build)),
    test_isolation: None,
};
fn run(test: impl FnOnce() + Send + 'static) {
    HeadlessUnitTestSession::get_or_start_for_assembly(Some(&ASSEMBLY))
        .dispatch(
            move || {
                // CI runs these tests alone and says so: the tables must be off there, or the
                // tests prove nothing.
                if std::env::var_os("FERROUI_EXPECT_NO_TYPE_TABLES").is_some() {
                    assert!(!ValueTypes::TYPE_TABLES, "ferroui-base was built with type-tables");
                }
                ferrodock_model_reactiveui_ferro::register_types();
                crate::register_types();
                let app = Application::current().unwrap();
                app.styles().clear();
                app.styles().add(ferroui_themes_fluent::FluentTheme::new().as_style());
                app.styles().add(DockFluentTheme::new().as_style());
                test();
            },
            CancellationToken::none(),
        )
        .wait()
        .unwrap();
}
fn show(control: Ref<Control>) -> Ref<Window> {
    let window = Window::new();
    window.set_width(400.0);
    window.set_height(300.0);
    window.set_content(Some(Control::boxed(&control)));
    window.show();
    ferroui_base::threading::Dispatcher::ui_thread().run_jobs(None);
    window
}
/// The model a binding produced, whichever interface it is boxed as.
fn dockable_of(value: Option<BoxedValue>) -> Option<Rc<dyn IDockable>> {
    let value = value?;
    if let Some(model) = value.downcast_ref::<Rc<dyn IDockable>>() {
        return Some(model.clone());
    }
    if let Some(model) = value.downcast_ref::<Rc<dyn IToolDock>>() {
        return Some(model.clone());
    }
    if let Some(model) = value.downcast_ref::<Rc<dyn ITool>>() {
        return Some(model.clone());
    }
    ValueTypes::try_cast(&value, ValueType::of::<Rc<dyn IDockable>>())?.downcast_ref::<Rc<dyn IDockable>>().cloned()
}
fn tool(factory: &Rc<Factory>, owner: &Rc<ToolDock>, id: &str) -> Rc<Tool> {
    let tool = Tool::new();
    tool.set_id(id.into());
    tool.set_title(id.into());
    tool.set_owner(Some(owner.clone()));
    tool.set_factory(Some(factory.clone()));
    tool
}

#[test]
fn the_active_tool_follows_the_tool_dock() {
    run(|| {
        let factory = Factory::new();
        let tool_dock = ToolDock::new();
        tool_dock.set_factory(Some(factory.clone()));
        let first = tool(&factory, &tool_dock, "first");
        let second = tool(&factory, &tool_dock, "second");
        let tools = ListHandle::<Option<Rc<dyn IDockable>>>::new();
        tools.add(Some(first.clone()));
        tools.add(Some(second.clone()));
        tool_dock.set_visible_dockables(Some(tools));
        tool_dock.set_active_dockable(Some(first.clone()));

        let control = ToolControl::new();
        control.set_data_context(Some(to_dockable_value(tool_dock.clone())));
        let _window = show(control.clone().upcast());
        let dockable = control
            .get_visual_descendants()
            .find_map(|v| v.cast::<DockableControl>())
            .expect("the template of the tool control has its dockable control");
        let active = dockable_of(dockable.data_context()).expect("the active tool is the data context");
        assert_eq!(active.id(), "first");

        tool_dock.set_active_dockable(Some(second.clone()));
        ferroui_base::threading::Dispatcher::ui_thread().run_jobs(None);
        let active = dockable_of(dockable.data_context()).expect("the active tool is the data context");
        assert_eq!(active.id(), "second", "the tab switch did not reach the content");
    });
}

#[test]
fn the_pinned_flyout_follows_the_root_dock() {
    run(|| {
        let factory = Factory::new();
        let root = RootDock::new();
        root.set_factory(Some(factory.clone()));
        let pinned = ToolDock::new();
        pinned.set_id("pinned".into());
        pinned.set_factory(Some(factory.clone()));
        let tools = ListHandle::<Option<Rc<dyn IDockable>>>::new();
        tools.add(Some(tool(&factory, &pinned, "left")));
        pinned.set_visible_dockables(Some(tools));

        let control = PinnedDockControl::new();
        control.set_data_context(Some(to_dockable_value(root.clone())));
        let _window = show(control.clone().upcast());
        let content = control
            .get_visual_descendants()
            .filter_map(|v| v.cast::<ContentControl>())
            .find(|c| c.name().as_deref() == Some("PART_PinnedDock"))
            .expect("the template of the pinned dock control has its content");
        assert!(dockable_of(content.content()).is_none());

        root.set_pinned_dock(Some(pinned.clone() as Rc<dyn IToolDock>));
        ferroui_base::threading::Dispatcher::ui_thread().run_jobs(None);
        let shown = dockable_of(content.content()).expect("the pinned dock is the content of the flyout");
        assert_eq!(shown.id(), "pinned", "the pinned dock did not reach the flyout");
    });
}
