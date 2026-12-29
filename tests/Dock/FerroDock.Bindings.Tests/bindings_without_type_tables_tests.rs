//! The bindings of the Fluent dock theme follow the models without the tables of types
//! (`ferroui-base/type-tables` off, which these tests are built without; #1549, item 2): the
//! active tool of a tool dock (`ToolControl.xaml`, the tab strip's
//! `SelectedItem="{Binding ActiveDockable, Mode=TwoWay}"` and the content's
//! `DataContext="{Binding ActiveDockable}"`) and the pinned dock of a root dock
//! (`PinnedDockControl.xaml`, `Content="{Binding PinnedDock}"`).
use ferrodock::themes::fluent::DockFluentTheme;
use ferrodock::controls::{DockableControl, PinnedDockControl, ToolControl, ToolTabStrip};
use ferrodock::model_projection::to_dockable_value;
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
use ferroui_controls::{AppBuilder, Application, Border, Control, ContentControl, Window};
use ferroui_platform_integration::headless::{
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
/// Runs `test` on the thread of the headless application and fails the test with what it returns
/// (a panic there does not reach the output of the test harness).
fn run(test: impl FnOnce() -> Result<(), String> + Send + 'static) {
    let result = HeadlessUnitTestSession::get_or_start_for_assembly(Some(&ASSEMBLY))
        .dispatch_result(
            move || {
                // CI runs these tests alone and says so: the tables must be off there, or the
                // tests prove nothing.
                if std::env::var_os("FERROUI_EXPECT_NO_TYPE_TABLES").is_some() {
                    assert!(!ValueTypes::TYPE_TABLES, "ferroui-base was built with type-tables");
                }
                // The controls, the ReactiveUI metadata and the Fluent theme (the features of the
                // dependency).
                ferrodock::register_types();
                let app = Application::current().unwrap();
                app.styles().clear();
                app.styles().add(ferroui_themes_fluent::FluentTheme::new().as_style());
                app.styles().add(DockFluentTheme::new().as_style());
                test()
            },
            CancellationToken::none(),
        )
        .wait()
        .unwrap();
    if let Err(message) = result {
        panic!("{message}");
    }
}
/// What a value is, for the messages of the tests.
fn describe(value: &Option<BoxedValue>) -> String {
    match value {
        Some(value) => format!("{} ({:?})", (**value).type_name(), dockable_of(Some(value.clone())).map(|d| d.id())),
        None => "nothing".to_string(),
    }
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
        // The dockable control of the content (in the tool control's `PART_Border`), not those of
        // the tab items: the template of a tab item has a `PART_Border` with a dockable control of
        // its own, whose data context is its tool, and comes first among the descendants.
        let Some(border) = control
            .get_visual_descendants()
            .filter_map(|v| v.cast::<Border>())
            .find(|b| {
                b.name().as_deref() == Some("PART_Border")
                    && b.templated_parent().is_some_and(|parent| parent.ptr_eq(&control))
            })
        else {
            return Err(format!("no PART_Border in the template (template: {})", control.template().is_some()));
        };
        let Some(dockable) = border.get_visual_descendants().find_map(|v| v.cast::<DockableControl>()) else {
            return Err("no dockable control in PART_Border".to_string());
        };
        let before = dockable.data_context();
        if dockable_of(before.clone()).map(|d| d.id()).as_deref() != Some("first") {
            return Err(format!("before the switch the data context is {}", describe(&before)));
        }

        let strip = control.get_visual_descendants().find_map(|v| v.cast::<ToolTabStrip>());
        let presenter = border
            .get_visual_descendants()
            .filter_map(|v| v.cast::<ContentControl>())
            .find(|c| c.name().as_deref() == Some("PART_ContentPresenter"));
        let state = || {
            format!(
                "content data context {}, tab strip selection {}, content presenter {}, the model's active dockable {:?}",
                describe(&dockable.data_context()),
                describe(&strip.as_ref().and_then(|s| s.selected_item())),
                describe(&presenter.as_ref().and_then(|p| p.content())),
                tool_dock.active_dockable().map(|d| d.id())
            )
        };

        tool_dock.set_active_dockable(Some(second.clone()));
        ferroui_base::threading::Dispatcher::ui_thread().run_jobs(None);
        // The tab strip follows the model (`SelectedItem="{Binding ActiveDockable, Mode=TwoWay}"`):
        // without the dock model metadata its binding never sees the change.
        let Some(strip) = strip.as_ref() else {
            return Err("no tool tab strip in the template".to_string());
        };
        if dockable_of(strip.selected_item()).map(|d| d.id()).as_deref() != Some("second") {
            return Err(format!("the tab switch did not reach the tab strip: {}", state()));
        }
        // The content follows too (`DataContext="{Binding ActiveDockable}"` of the dockable
        // control in `PART_Border`, #1568).
        if dockable_of(dockable.data_context()).map(|d| d.id()).as_deref() != Some("second") {
            return Err(format!("the tab switch did not reach the content: {}", state()));
        }
        Ok(())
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
        let Some(content) = control
            .get_visual_descendants()
            .filter_map(|v| v.cast::<ContentControl>())
            .find(|c| c.name().as_deref() == Some("PART_PinnedDock"))
        else {
            return Err("no PART_PinnedDock in the template".to_string());
        };
        if content.content().is_some() {
            return Err(format!("before the pin the flyout shows {}", describe(&content.content())));
        }

        root.set_pinned_dock(Some(pinned.clone() as Rc<dyn IToolDock>));
        ferroui_base::threading::Dispatcher::ui_thread().run_jobs(None);
        let shown = content.content();
        if dockable_of(shown.clone()).map(|d| d.id()).as_deref() != Some("pinned") {
            return Err(format!("the pinned dock did not reach the flyout: it shows {}", describe(&shown)));
        }
        Ok(())
    });
}
