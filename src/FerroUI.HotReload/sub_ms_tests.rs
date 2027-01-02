//! Unit tests for sub-millisecond stateful XAML, theme, style, and state-preservation hot reload.

use crate::{
    ContentReloadTarget, HotReloadSession, PanelReloadTarget, ReloadError, ReloadStatus,
    ReloadTarget, ResourceReloadTarget, StyleReloadTarget,
};
use ferroui_base::controls::{ResourceDictionary, ResourceKey};
use ferroui_base::media::Color;
use ferroui_base::styling::{ControlTheme, Setter, Style, ThemeVariant};
use ferroui_base::threading::Dispatcher;
use ferroui_base::{Ref, Vector};
use ferroui_controls::presenters::{ContentPresenter, ScrollContentPresenter};
use ferroui_controls::primitives::RangeBase;
use ferroui_controls::templates::FuncControlTemplate;
use ferroui_controls::testing::{TestServices, UnitTestApplication};
use ferroui_controls::{
    Border, CheckBox, ContentControl, Control, Expander, Grid, ListBox, Panel, ScrollViewer,
    Slider, StackPanel, TextBlock, TextBox, ThemeVariantScope, TreeView, TreeViewItem, Window,
};
use ferroui_markup_xaml::{
    FromXamlObject, RuntimeXamlLoaderConfiguration, RuntimeXamlLoaderDocument,
};
use std::rc::Rc;

fn install_scroll_viewer_template(scroll: &Ref<ScrollViewer>) {
    let template = FuncControlTemplate::for_type::<ScrollViewer>(|_control, scope| {
        let presenter = ScrollContentPresenter::new();
        presenter.set_name(Some("PART_ContentPresenter".into()));
        scope.register("PART_ContentPresenter", presenter.clone().upcast::<ferroui_base::FerroObject>());
        presenter.set_can_horizontally_scroll(true);
        presenter.set_can_vertically_scroll(true);
        presenter.bind_to_templated_parent(
            ContentPresenter::content_property().as_property(),
            ContentControl::content_property().as_property(),
        );
        presenter.upcast::<Control>()
    });
    scroll.set_template(Some(template));
}

#[test]
fn in_place_xaml_patch_preserves_live_controls_scroll_selection_and_rolls_back() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    ferroui_controls::register_types();
    ferroui_markup_xaml::register_types();
    ferroui_markup_xaml_loader::FerroRuntimeXamlLoader::register();

    let uri = "ferres://subms/View.xaml";
    let initial = r#"<StackPanel xmlns="https://github.com/ferroui" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml" Spacing="4">
        <TextBlock Name="Title" Text="Hello"/>
        <TextBox Name="Editor"/>
        <ScrollViewer Name="Scroller" Height="80"><Border Width="120" Height="600"/></ScrollViewer>
        <ListBox Name="Items"><x:String>Alpha</x:String><x:String>Beta</x:String><x:String>Gamma</x:String></ListBox>
        <CheckBox Name="Flag"/>
    </StackPanel>"#;

    let window = Window::new();
    let host = ContentControl::new();
    window.set_content(Some(Control::boxed(&host.clone().upcast::<Control>())));

    let loaded = ferroui_markup_xaml_loader::FerroRuntimeXamlLoader::load_document(
        RuntimeXamlLoaderDocument::with_base_uri(
            Some(ferroui_base::utilities::UriRef::parse_absolute(uri).unwrap()),
            initial,
        ),
        None,
    )
    .unwrap();
    host.set_content(Some(loaded.clone()));
    let panel = Ref::<StackPanel>::from_xaml_object(&loaded).unwrap();
    let title = panel.children().get(0).cast::<TextBlock>().unwrap();
    let editor = panel.children().get(1).cast::<TextBox>().unwrap();
    let scroller = panel.children().get(2).cast::<ScrollViewer>().unwrap();
    let list_box = panel.children().get(3).cast::<ListBox>().unwrap();
    let check_box = panel.children().get(4).cast::<CheckBox>().unwrap();

    install_scroll_viewer_template(&scroller);
    window.show();
    Dispatcher::ui_thread().run_jobs(None);
    window.update_layout();

    // Mutate runtime UI state: text + selection + caret, scroll offset, ListBox selection, CheckBox state.
    editor.set_text(Some("unsaved notes"));
    editor.set_caret_index(7);
    editor.set_selection_start(2);
    editor.set_selection_end(7);
    scroller.set_offset(Vector::new(0.0, 140.0));
    list_box.set_selected_index(2);
    check_box.set_is_checked(Some(true));

    let mut session = HotReloadSession::for_runtime_documents().with_in_place_patching(true);
    session
        .register_document(uri.into(), initial.into())
        .unwrap();
    let target: Rc<dyn ReloadTarget> = Rc::new(ContentReloadTarget::new(
        &host,
        uri.into(),
        vec![],
        RuntimeXamlLoaderConfiguration::default(),
    ));
    session.register_target(&target);

    // Edit literal attributes (Spacing, Text, added Margin) without changing topology.
    let edited = initial
        .replace(r#"Spacing="4""#, r#"Spacing="12""#)
        .replace(r#"Text="Hello""#, r#"Text="Updated" Margin="6""#);
    session.submit(uri.into(), edited.clone());
    let outcome = session.apply_pending().unwrap();
    assert_eq!(outcome.status, ReloadStatus::Applied, "{outcome:?}");
    assert!(
        outcome.patched_in_place,
        "literal attribute edit must patch live tree in place"
    );

    // Exact same live control instances survive!
    let current_root = host.content().unwrap();
    let current_panel = Ref::<StackPanel>::from_xaml_object(&current_root).unwrap();
    assert!(current_panel.ptr_eq(&panel));
    assert!(current_panel.children().get(0).ptr_eq(&title.clone().upcast::<Control>()));
    assert!(current_panel.children().get(1).ptr_eq(&editor.clone().upcast::<Control>()));
    assert!(current_panel.children().get(2).ptr_eq(&scroller.clone().upcast::<Control>()));
    assert!(current_panel.children().get(3).ptr_eq(&list_box.clone().upcast::<Control>()));
    assert!(current_panel.children().get(4).ptr_eq(&check_box.clone().upcast::<Control>()));

    // Updated attributes applied cleanly.
    assert_eq!(panel.spacing(), 12.0);
    assert_eq!(title.text().as_deref(), Some("Updated"));
    assert_eq!(title.margin(), ferroui_base::Thickness::uniform(6.0));

    // All runtime UI state survived untouched!
    assert_eq!(editor.text().as_deref(), Some("unsaved notes"));
    assert_eq!(
        (editor.selection_start(), editor.selection_end(), editor.caret_index()),
        (2, 7, 7)
    );
    assert_eq!(scroller.offset().y, 140.0);
    assert_eq!(list_box.selected_index(), 2);
    assert_eq!(check_box.is_checked(), Some(true));

    // Removing the added Margin clears the local value back to default.
    let reverted_margin = edited.replace(r#" Margin="6""#, "");
    session.submit(uri.into(), reverted_margin.clone());
    let outcome = session.apply_pending().unwrap();
    assert_eq!(outcome.status, ReloadStatus::Applied);
    assert!(outcome.patched_in_place);
    assert_eq!(title.margin(), ferroui_base::Thickness::uniform(0.0));

    // Late rollback restores the exact prior property value.
    let rejected = reverted_margin.replace(r#"Text="Updated""#, r#"Text="RolledBack""#);
    session.submit(uri.into(), rejected);
    let outcome = session
        .apply_pending_with(|| Err(ReloadError::Failed("late rejection".into())))
        .unwrap();
    assert_eq!(outcome.status, ReloadStatus::Failed);
    assert_eq!(title.text().as_deref(), Some("Updated"));
    assert_eq!(scroller.offset().y, 140.0);

    window.close();
}

#[test]
fn panel_in_place_patch_updates_attached_properties_and_preserves_app_siblings() {
    let _scope = Dispatcher::unit_test_scope();
    ferroui_controls::register_types();
    ferroui_markup_xaml::register_types();
    ferroui_markup_xaml_loader::FerroRuntimeXamlLoader::register();

    let uri = "ferres://subms/GridPanel.xaml";
    let baseline = r#"<Grid xmlns="https://github.com/ferroui">
        <TextBlock Name="Label" Grid.Row="0">Initial</TextBlock>
    </Grid>"#;

    let loaded = ferroui_markup_xaml_loader::FerroRuntimeXamlLoader::load_document(
        RuntimeXamlLoaderDocument::with_base_uri(
            Some(ferroui_base::utilities::UriRef::parse_absolute(uri).unwrap()),
            baseline,
        ),
        None,
    )
    .unwrap();
    let grid = Ref::<Grid>::from_xaml_object(&loaded).unwrap();
    let label = grid.children().get(0).cast::<TextBlock>().unwrap();
    let app_sibling = Border::new();
    grid.children()
        .add(app_sibling.clone().upcast::<Control>());

    let panel_ref: Ref<Panel> = grid.clone().upcast();
    let target: Rc<dyn ReloadTarget> = Rc::new(
        PanelReloadTarget::new(
            &panel_ref,
            0..1,
            uri.into(),
            baseline.into(),
            RuntimeXamlLoaderConfiguration::default(),
        )
        .unwrap()
        .with_in_place_patching(true),
    );
    let mut session = HotReloadSession::new().with_in_place_patching(true);
    session
        .register_document(uri.into(), baseline.into())
        .unwrap();
    session.register_target(&target);

    let updated = baseline
        .replace(r#"Grid.Row="0""#, r#"Grid.Row="2""#)
        .replace(">Initial<", ">Patched<");
    session.submit(uri.into(), updated);
    let outcome = session.apply_pending().unwrap();
    assert_eq!(outcome.status, ReloadStatus::Applied, "{outcome:?}");
    assert!(outcome.patched_in_place);
    assert_eq!(Grid::get_row(&label.clone().upcast::<Control>()), 2);
    assert_eq!(label.text().as_deref(), Some("Patched"));
    assert_eq!(grid.children().count(), 2);
    assert!(grid.children().get(0).ptr_eq(&label.upcast::<Control>()));
    assert!(grid.children().get(1).ptr_eq(&app_sibling.upcast::<Control>()));
}

#[test]
fn in_place_resource_dictionary_and_smart_static_pruning_preserve_dynamic_consumers() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    ferroui_controls::register_types();
    ferroui_markup_xaml::register_types();
    ferroui_markup_xaml_loader::FerroRuntimeXamlLoader::register();

    let colors_uri = "ferres://subms/Colors.xaml";
    let dynamic_uri = "ferres://subms/DynamicView.xaml";
    let static_uri = "ferres://subms/StaticView.xaml";

    let colors_v1 = r##"<ResourceDictionary xmlns="https://github.com/ferroui" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml">
        <ResourceDictionary.ThemeDictionaries>
            <ResourceDictionary x:Key="Light">
                <SolidColorBrush x:Key="AccentBrush" Color="#FF112233"/>
            </ResourceDictionary>
            <ResourceDictionary x:Key="Dark">
                <SolidColorBrush x:Key="AccentBrush" Color="#FF334455"/>
            </ResourceDictionary>
        </ResourceDictionary.ThemeDictionaries>
        <x:Double x:Key="CardWidth">120</x:Double>
    </ResourceDictionary>"##;

    let dynamic_view = r#"<Border xmlns="https://github.com/ferroui" Background="{DynamicResource AccentBrush}"/>"#;
    let static_view = r#"<Border xmlns="https://github.com/ferroui" Width="{StaticResource CardWidth}"/>"#;

    let dict_val = ferroui_markup_xaml_loader::FerroRuntimeXamlLoader::load_document(
        RuntimeXamlLoaderDocument::with_base_uri(
            Some(ferroui_base::utilities::UriRef::parse_absolute(colors_uri).unwrap()),
            colors_v1,
        ),
        None,
    )
    .unwrap();
    let live_dict = Ref::<ResourceDictionary>::from_xaml_object(&dict_val).unwrap();
    let app_key = ResourceKey::from("AppOwned");
    live_dict.add_value(app_key.clone(), 42i32);

    let window = Window::new();
    let scope = ThemeVariantScope::new();
    scope.set_requested_theme_variant(Some(ThemeVariant::light()));
    ferroui_controls::Application::current()
        .unwrap()
        .resources()
        .add_merged_dictionary(live_dict.clone());

    let panel = StackPanel::new();
    let dyn_host = ContentControl::new();
    let stat_host = ContentControl::new();
    panel.children().add(dyn_host.clone().upcast::<Control>());
    panel.children().add(stat_host.clone().upcast::<Control>());
    scope.set_child(Some(panel.clone().upcast::<Control>()));
    window.set_content(Some(Control::boxed(&scope.clone().upcast::<Control>())));

    let dyn_content = ferroui_markup_xaml_loader::FerroRuntimeXamlLoader::load_document(
        RuntimeXamlLoaderDocument::new(dynamic_view),
        None,
    )
    .unwrap();
    dyn_host.set_content(Some(dyn_content.clone()));
    let dyn_border = Ref::<Border>::from_xaml_object(&dyn_content).unwrap();

    let stat_content = ferroui_markup_xaml_loader::FerroRuntimeXamlLoader::load_document(
        RuntimeXamlLoaderDocument::new(static_view),
        None,
    )
    .unwrap();
    stat_host.set_content(Some(stat_content.clone()));
    window.show();
    Dispatcher::ui_thread().run_jobs(None);

    let mut session = HotReloadSession::for_runtime_documents().with_in_place_patching(true);
    session
        .register_document(colors_uri.into(), colors_v1.into())
        .unwrap();
    session
        .register_document(dynamic_uri.into(), dynamic_view.into())
        .unwrap();
    session
        .register_document(static_uri.into(), static_view.into())
        .unwrap();

    // Capture ownership of live_dict BEFORE adding app key so AppOwned survives every reload.
    live_dict.remove(&app_key);
    let res_target: Rc<dyn ReloadTarget> = Rc::new(ResourceReloadTarget::in_place(
        &live_dict,
        colors_uri.into(),
        RuntimeXamlLoaderConfiguration::default(),
    ));
    live_dict.add_value(app_key.clone(), 42i32);

    let dyn_target: Rc<dyn ReloadTarget> = Rc::new(ContentReloadTarget::new(
        &dyn_host,
        dynamic_uri.into(),
        vec![colors_uri.into()],
        RuntimeXamlLoaderConfiguration::default(),
    ));
    let stat_target: Rc<dyn ReloadTarget> = Rc::new(ContentReloadTarget::new(
        &stat_host,
        static_uri.into(),
        vec![colors_uri.into()],
        RuntimeXamlLoaderConfiguration::default(),
    ));
    session.register_target(&res_target);
    session.register_target(&dyn_target);
    session.register_target(&stat_target);

    // Edit ONLY AccentBrush (Light theme):
    // - live_dict updates in place (preserving AppOwned key)
    // - DynamicView's Border is NOT rebuilt (same pointer!) yet gets the new brush color!
    // - StaticView is NOT rebuilt either because CardWidth didn't change!
    let colors_v2 = colors_v1.replace("#FF112233", "#FFAA5500");
    session.submit(colors_uri.into(), colors_v2.clone());
    let outcome = session.apply_pending().unwrap();
    assert_eq!(outcome.status, ReloadStatus::Applied, "{outcome:?}");
    assert!(outcome.patched_in_place);

    // AppOwned key survived!
    assert_eq!(
        live_dict
            .try_get_value(&app_key)
            .flatten()
            .and_then(|v| v.downcast_ref::<i32>().copied()),
        Some(42)
    );
    // DynamicView Border kept its exact live identity and updated its Background!
    let after_dyn = Ref::<Border>::from_xaml_object(&dyn_host.content().unwrap()).unwrap();
    assert!(after_dyn.ptr_eq(&dyn_border));
    let brush = dyn_border.background().unwrap();
    let solid = brush.as_solid_color_brush().unwrap();
    assert_eq!(solid.color(), Color::from_argb(0xFF, 0xAA, 0x55, 0x00));
    // StaticView was skipped because CardWidth didn't change!
    assert!(Rc::ptr_eq(&stat_host.content().unwrap(), &stat_content));

    // Now edit CardWidth: StaticView (which uses StaticResource CardWidth) updates, while
    // DynamicView STILL keeps its exact live Border identity!
    let colors_v3 = colors_v2.replace(">120<", ">250<");
    session.submit(colors_uri.into(), colors_v3);
    let outcome = session.apply_pending().unwrap();
    assert_eq!(outcome.status, ReloadStatus::Applied, "{outcome:?}");
    let after_dyn = Ref::<Border>::from_xaml_object(&dyn_host.content().unwrap()).unwrap();
    assert!(after_dyn.ptr_eq(&dyn_border));
    let after_stat = Ref::<Border>::from_xaml_object(&stat_host.content().unwrap()).unwrap();
    assert_eq!(after_stat.width(), 250.0);
    window.close();
}

#[test]
fn live_implicit_control_theme_hot_reload_updates_attached_controls_without_recreating_them() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    ferroui_controls::register_types();
    ferroui_markup_xaml::register_types();
    ferroui_markup_xaml_loader::FerroRuntimeXamlLoader::register();

    let theme_uri = "ferres://subms/Themes.xaml";
    let theme_xaml = |width: f64| {
        format!(
            r#"<ResourceDictionary xmlns="https://github.com/ferroui" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml">
                <ControlTheme x:Key="{{x:Type Border}}" TargetType="Border">
                    <Setter Property="Width" Value="{width}"/>
                </ControlTheme>
            </ResourceDictionary>"#
        )
    };

    let v1 = theme_xaml(111.0);
    let dict_val = ferroui_markup_xaml_loader::FerroRuntimeXamlLoader::load_document(
        RuntimeXamlLoaderDocument::with_base_uri(
            Some(ferroui_base::utilities::UriRef::parse_absolute(theme_uri).unwrap()),
            &v1,
        ),
        None,
    )
    .unwrap();
    let merged_dict = Ref::<ResourceDictionary>::from_xaml_object(&dict_val).unwrap();

    let window = Window::new();
    window.resources().add_merged_dictionary(merged_dict);
    let border = Border::new();
    window.set_content(Some(Control::boxed(&border.clone().upcast::<Control>())));
    window.show();
    Dispatcher::ui_thread().run_jobs(None);
    assert_eq!(border.width(), 111.0);

    let target: Rc<dyn ReloadTarget> = Rc::new(
        ResourceReloadTarget::merged(
            &window.resources(),
            0,
            theme_uri.into(),
            RuntimeXamlLoaderConfiguration::default(),
        )
        .unwrap(),
    );
    let mut session = HotReloadSession::new();
    session.register_document(theme_uri.into(), v1).unwrap();
    session.register_target(&target);

    // Hot-reload the implicit ControlTheme: the ALREADY-ATTACHED Border updates live
    // without being detached or recreated!
    session.submit(theme_uri.into(), theme_xaml(222.0));
    let outcome = session.apply_pending().unwrap();
    assert_eq!(outcome.status, ReloadStatus::Applied, "{outcome:?}");
    assert_eq!(border.width(), 222.0);
    assert!(
        Ref::<Border>::from_xaml_object(&window.content().unwrap())
            .unwrap()
            .ptr_eq(&border)
    );

    // Verify ControlTheme setter/style fast path too.
    let style_uri = "ferres://subms/FastStyles.xaml";
    let style_v1 = r#"<Styles xmlns="https://github.com/ferroui">
        <Style Selector="Border">
            <Setter Property="Height" Value="40"/>
        </Style>
    </Styles>"#;
    let initial_style = Style::new();
    initial_style.setters().add(Setter::new(
        ferroui_base::layout::Layoutable::height_property(),
        20.0,
    ));
    window.styles().add(initial_style);
    let style_target: Rc<dyn ReloadTarget> = Rc::new(
        StyleReloadTarget::contribution(
            &window.styles(),
            0,
            style_uri.into(),
            RuntimeXamlLoaderConfiguration::default(),
        )
        .unwrap(),
    );
    session
        .register_document(style_uri.into(), style_v1.into())
        .unwrap();
    session.register_target(&style_target);
    session.submit(style_uri.into(), style_v1.replace("40", "75"));
    let outcome = session.apply_pending().unwrap();
    assert_eq!(outcome.status, ReloadStatus::Applied, "{outcome:?}");
    border.apply_styling();
    assert_eq!(border.height(), 75.0);

    let _unused: Option<Ref<ControlTheme>> = border.get_effective_theme();
    window.close();
}

#[test]
fn structural_reload_preserves_unnamed_scroll_tree_slider_toggle_and_expander_state() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    ferroui_controls::register_types();
    ferroui_markup_xaml::register_types();
    ferroui_markup_xaml_loader::FerroRuntimeXamlLoader::register();

    let uri = "ferres://subms/StructuralState.xaml";
    let source = |extra_label: &str| {
        format!(
            r#"<StackPanel xmlns="https://github.com/ferroui" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml">
                <ScrollViewer Height="60">
                    <ScrollViewer.Template>
                        <ControlTemplate>
                            <ScrollContentPresenter Name="PART_ContentPresenter" Content="{{TemplateBinding Content}}" CanVerticallyScroll="True"/>
                        </ControlTemplate>
                    </ScrollViewer.Template>
                    <Border Width="100" Height="600"/>
                </ScrollViewer>
                <CheckBox Name="Toggle"/>
                <Slider Name="Volume" Minimum="0" Maximum="100"/>
                <Expander Name="Details"/>
                <TreeView Name="Tree">
                    <TreeViewItem Name="NodeA" Header="A"/>
                    <TreeViewItem Name="NodeB" Header="B"/>
                </TreeView>
                {extra_label}
            </StackPanel>"#
        )
    };

    let v1 = source("");
    let window = Window::new();
    let host = ContentControl::new();
    window.set_content(Some(Control::boxed(&host.clone().upcast::<Control>())));

    let loaded = ferroui_markup_xaml_loader::FerroRuntimeXamlLoader::load_document(
        RuntimeXamlLoaderDocument::new(&v1),
        None,
    )
    .unwrap();
    host.set_content(Some(loaded.clone()));
    window.show();
    Dispatcher::ui_thread().run_jobs(None);
    window.update_layout();

    let panel = Ref::<StackPanel>::from_xaml_object(&loaded).unwrap();
    let sv = panel.children().get(0).cast::<ScrollViewer>().unwrap();
    let toggle = panel.children().get(1).cast::<CheckBox>().unwrap();
    let slider = panel.children().get(2).cast::<Slider>().unwrap();
    let expander = panel.children().get(3).cast::<Expander>().unwrap();
    let tree = panel.children().get(4).cast::<TreeView>().unwrap();
    let node_a = tree
        .items()
        .get_at(0)
        .and_then(|v| Ref::<TreeViewItem>::from_xaml_object(&v))
        .unwrap();

    sv.set_offset(Vector::new(0.0, 95.0));
    toggle.set_is_checked(Some(true));
    slider.set_value(RangeBase::value_property(), 67.5);
    expander.set_is_expanded(true);
    node_a.set_is_expanded(true);

    let mut session = HotReloadSession::for_runtime_documents().with_in_place_patching(true);
    session.register_document(uri.into(), v1).unwrap();
    let target: Rc<dyn ReloadTarget> = Rc::new(ContentReloadTarget::new(
        &host,
        uri.into(),
        vec![],
        RuntimeXamlLoaderConfiguration::default(),
    ));
    session.register_target(&target);

    // Structural change (adding a new child element) forces full rebuild + ViewState restoration!
    session.submit(uri.into(), source(r#"<TextBlock Text="Added"/>"#));
    let outcome = session.apply_pending().unwrap();
    assert_eq!(outcome.status, ReloadStatus::Applied, "{outcome:?}");
    assert!(!outcome.patched_in_place);
    Dispatcher::ui_thread().run_jobs(None);

    let new_panel = Ref::<StackPanel>::from_xaml_object(&host.content().unwrap()).unwrap();
    assert!(!new_panel.ptr_eq(&panel));
    let new_sv = new_panel.children().get(0).cast::<ScrollViewer>().unwrap();
    let new_toggle = new_panel.children().get(1).cast::<CheckBox>().unwrap();
    let new_slider = new_panel.children().get(2).cast::<Slider>().unwrap();
    let new_expander = new_panel.children().get(3).cast::<Expander>().unwrap();
    let new_tree = new_panel.children().get(4).cast::<TreeView>().unwrap();
    let new_node_a = new_tree
        .items()
        .get_at(0)
        .and_then(|v| Ref::<TreeViewItem>::from_xaml_object(&v))
        .unwrap();

    assert_eq!(new_sv.offset().y, 95.0);
    assert_eq!(new_toggle.is_checked(), Some(true));
    assert_eq!(new_slider.value(), 67.5);
    assert!(new_expander.is_expanded());
    assert!(new_node_a.is_expanded());

    window.close();
}

#[test]
fn tab_control_and_nested_tree_view_selection_survive_structural_reload_without_stamping_untouched_controls() {
    use ferroui_controls::TabControl;
    let _app = UnitTestApplication::start(TestServices::styled_window());
    ferroui_controls::register_types();
    ferroui_markup_xaml::register_types();
    ferroui_markup_xaml_loader::FerroRuntimeXamlLoader::register();

    let uri = "ferres://subms/TabTreeState.xaml";
    let source = |extra: &str| {
        format!(
            r#"<StackPanel xmlns="https://github.com/ferroui">
                <StackPanel.Styles>
                    <Style Selector="CheckBox.styled">
                        <Setter Property="IsChecked" Value="True"/>
                    </Style>
                </StackPanel.Styles>
                <TabControl Name="Tabs">
                    <TabItem Header="Overview"><TextBlock Text="One"/></TabItem>
                    <TabItem Header="Shaders"><TextBlock Text="Two"/></TabItem>
                    <TabItem Header="Metrics"><TextBlock Text="Three"/></TabItem>
                </TabControl>
                <TreeView Name="Tree">
                    <TreeViewItem Name="ParentNode" Header="Root">
                        <TreeViewItem Name="ChildNode" Header="NestedLeaf"/>
                    </TreeViewItem>
                </TreeView>
                <CheckBox Name="UntouchedStyled" Classes="styled"/>
                {extra}
            </StackPanel>"#
        )
    };

    let v1 = source("");
    let window = Window::new();
    let host = ContentControl::new();
    window.set_content(Some(Control::boxed(&host.clone().upcast::<Control>())));

    let loaded = ferroui_markup_xaml_loader::FerroRuntimeXamlLoader::load_document(
        RuntimeXamlLoaderDocument::new(&v1),
        None,
    )
    .unwrap();
    host.set_content(Some(loaded.clone()));
    window.show();
    Dispatcher::ui_thread().run_jobs(None);
    window.update_layout();

    let panel = Ref::<StackPanel>::from_xaml_object(&loaded).unwrap();
    let tabs = panel.children().get(0).cast::<TabControl>().unwrap();
    let tree = panel.children().get(1).cast::<TreeView>().unwrap();
    let untouched = panel.children().get(2).cast::<CheckBox>().unwrap();

    // TabControl defaults to ALWAYS_SELECTED (index 0); select tab 2 ("Metrics").
    tabs.set_selected_index(2);
    assert_eq!(tabs.selected_index(), 2);

    // Expand ParentNode and select nested ChildNode.
    let parent_node = tree
        .items()
        .get_at(0)
        .and_then(|v| Ref::<TreeViewItem>::from_xaml_object(&v))
        .unwrap();
    parent_node.set_is_expanded(true);
    let child_boxed = parent_node.items().get_at(0).unwrap();
    tree.set_selected_item(Some(child_boxed));

    // Untouched styled CheckBox is checked via Style (not LocalValue).
    assert_eq!(untouched.is_checked(), Some(true));
    assert!(untouched
        .get_local_value(ferroui_controls::primitives::ToggleButton::is_checked_property())
        .is_none());

    let mut session = HotReloadSession::for_runtime_documents().with_in_place_patching(true);
    session.register_document(uri.into(), v1).unwrap();
    let target: Rc<dyn ReloadTarget> = Rc::new(ContentReloadTarget::new(
        &host,
        uri.into(),
        vec![],
        RuntimeXamlLoaderConfiguration::default(),
    ));
    session.register_target(&target);

    // Structural edit forces rebuild + ViewState restoration.
    session.submit(uri.into(), source(r#"<TextBlock Text="Extra"/>"#));
    let outcome = session.apply_pending().unwrap();
    assert_eq!(outcome.status, ReloadStatus::Applied, "{outcome:?}");
    assert!(!outcome.patched_in_place);
    Dispatcher::ui_thread().run_jobs(None);

    let new_panel = Ref::<StackPanel>::from_xaml_object(&host.content().unwrap()).unwrap();
    let new_tabs = new_panel.children().get(0).cast::<TabControl>().unwrap();
    let new_tree = new_panel.children().get(1).cast::<TreeView>().unwrap();
    let new_untouched = new_panel.children().get(2).cast::<CheckBox>().unwrap();

    // TabControl restored tab index 2 even though ALWAYS_SELECTED initialized index 0!
    assert_eq!(new_tabs.selected_index(), 2);

    // Nested TreeViewItem expansion and selection survived!
    let new_parent = new_tree
        .items()
        .get_at(0)
        .and_then(|v| Ref::<TreeViewItem>::from_xaml_object(&v))
        .unwrap();
    let new_child = new_parent
        .items()
        .get_at(0)
        .and_then(|v| Ref::<TreeViewItem>::from_xaml_object(&v))
        .unwrap();
    assert!(new_parent.is_expanded());
    let selected = new_tree
        .selected_item()
        .and_then(|v| Ref::<TreeViewItem>::from_xaml_object(&v))
        .expect("nested TreeViewItem selection must be restored");
    assert!(selected.ptr_eq(&new_child));

    // Untouched styled CheckBox must NOT have LocalValue stamped over its Style!
    assert_eq!(new_untouched.is_checked(), Some(true));
    assert!(new_untouched
        .get_local_value(ferroui_controls::primitives::ToggleButton::is_checked_property())
        .is_none());

    window.close();
}

#[test]
fn transitive_static_resource_dependency_rebuilds_affected_consumer_and_preserves_app_keys_in_preview() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    ferroui_controls::register_types();
    ferroui_markup_xaml::register_types();
    ferroui_markup_xaml_loader::FerroRuntimeXamlLoader::register();

    let base_uri = "ferres://subms/BaseTokens.xaml";
    let derived_uri = "ferres://subms/DerivedTokens.xaml";
    let view_uri = "ferres://subms/ConsumerView.xaml";

    let base_v1 = r##"<ResourceDictionary xmlns="https://github.com/ferroui" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml">
        <Color x:Key="BrandColor">#FF112233</Color>
    </ResourceDictionary>"##;
    let derived_v1 = r##"<ResourceDictionary xmlns="https://github.com/ferroui" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml">
        <SolidColorBrush x:Key="BrandBrush" Color="{StaticResource BrandColor}"/>
    </ResourceDictionary>"##;
    let view_src = r#"<Border xmlns="https://github.com/ferroui" Background="{StaticResource BrandBrush}" Width="{StaticResource AppWidth}"/>"#;

    let app_resources = ferroui_controls::Application::current().unwrap().resources();
    let base_val = ferroui_markup_xaml_loader::FerroRuntimeXamlLoader::load_document(
        RuntimeXamlLoaderDocument::with_base_uri(
            Some(ferroui_base::utilities::UriRef::parse_absolute(base_uri).unwrap()),
            base_v1,
        ),
        None,
    )
    .unwrap();
    let base_dict = Ref::<ResourceDictionary>::from_xaml_object(&base_val).unwrap();
    app_resources.add_merged_dictionary(base_dict.clone());
    // App-owned key on the in-place dictionary must be visible during StaticResource consumer preview!
    let base_target: Rc<dyn ReloadTarget> = Rc::new(ResourceReloadTarget::in_place(
        &base_dict,
        base_uri.into(),
        RuntimeXamlLoaderConfiguration::default(),
    ));
    base_dict.add_value("AppWidth", 180.0f64);

    let derived_val = ferroui_markup_xaml_loader::FerroRuntimeXamlLoader::load_document(
        RuntimeXamlLoaderDocument::with_base_uri(
            Some(ferroui_base::utilities::UriRef::parse_absolute(derived_uri).unwrap()),
            derived_v1,
        ),
        None,
    )
    .unwrap();
    let derived_dict = Ref::<ResourceDictionary>::from_xaml_object(&derived_val).unwrap();
    app_resources.add_merged_dictionary(derived_dict.clone());
    let derived_target: Rc<dyn ReloadTarget> = Rc::new(ResourceReloadTarget::in_place(
        &derived_dict,
        derived_uri.into(),
        RuntimeXamlLoaderConfiguration::default(),
    ));

    let host = ContentControl::new();
    let view_val = ferroui_markup_xaml_loader::FerroRuntimeXamlLoader::load_document(
        RuntimeXamlLoaderDocument::new(view_src),
        None,
    )
    .unwrap();
    host.set_content(Some(view_val));

    let mut session = HotReloadSession::for_runtime_documents().with_in_place_patching(true);
    session.register_document(base_uri.into(), base_v1.into()).unwrap();
    session.register_document(derived_uri.into(), derived_v1.into()).unwrap();
    session.register_document(view_uri.into(), view_src.into()).unwrap();
    session.register_target(&base_target);
    session.register_target(&derived_target);
    let view_target: Rc<dyn ReloadTarget> = Rc::new(ContentReloadTarget::new(
        &host,
        view_uri.into(),
        vec![base_uri.into(), derived_uri.into()],
        RuntimeXamlLoaderConfiguration::default(),
    ));
    session.register_target(&view_target);

    // Edit BrandColor -> transitively affects BrandBrush -> view_target MUST rebuild (not be skipped!)
    // AND ComposedPreviewNode MUST expose base_dict's app-owned `AppWidth` key during rebuild!
    session.submit(base_uri.into(), base_v1.replace("#FF112233", "#FFCC4411"));
    let outcome = session.apply_pending().unwrap();
    assert_eq!(outcome.status, ReloadStatus::Applied, "{outcome:?}");
    assert!(!outcome.patched_in_place, "mixed resource + rebuilt view must report patched_in_place=false");
    let rebuilt = Ref::<Border>::from_xaml_object(&host.content().unwrap()).unwrap();
    assert_eq!(rebuilt.width(), 180.0);
}

#[test]
fn styles_resources_implicit_control_theme_updates_live_attached_controls() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    ferroui_controls::register_types();
    ferroui_markup_xaml::register_types();
    ferroui_markup_xaml_loader::FerroRuntimeXamlLoader::register();

    let style_uri = "ferres://subms/StyleThemes.xaml";
    let make_style = |width: f64| {
        format!(
            r#"<Styles xmlns="https://github.com/ferroui" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml">
                <Styles.Resources>
                    <ControlTheme x:Key="{{x:Type Border}}" TargetType="Border">
                        <Setter Property="Width" Value="{width}"/>
                    </ControlTheme>
                </Styles.Resources>
            </Styles>"#
        )
    };
    let v1 = make_style(64.0);
    let loaded = ferroui_markup_xaml_loader::FerroRuntimeXamlLoader::load_document(
        RuntimeXamlLoaderDocument::with_base_uri(
            Some(ferroui_base::utilities::UriRef::parse_absolute(style_uri).unwrap()),
            &v1,
        ),
        None,
    )
    .unwrap();
    let initial = Rc::<dyn ferroui_base::styling::IStyle>::from_xaml_object(&loaded).unwrap();

    let window = Window::new();
    window.styles().add(initial);
    let border = Border::new();
    window.set_content(Some(Control::boxed(&border.clone().upcast::<Control>())));
    window.show();
    Dispatcher::ui_thread().run_jobs(None);
    assert_eq!(border.width(), 64.0);

    let target: Rc<dyn ReloadTarget> = Rc::new(
        StyleReloadTarget::contribution(
            &window.styles(),
            0,
            style_uri.into(),
            RuntimeXamlLoaderConfiguration::default(),
        )
        .unwrap(),
    );
    let mut session = HotReloadSession::new();
    session.register_document(style_uri.into(), v1).unwrap();
    session.register_target(&target);

    session.submit(style_uri.into(), make_style(128.0));
    let outcome = session.apply_pending().unwrap();
    assert_eq!(outcome.status, ReloadStatus::Applied, "{outcome:?}");
    assert_eq!(border.width(), 128.0);
    window.close();
}

#[test]
fn is_wgsl_document_requires_extension_and_register_document_file_works() {
    assert!(crate::is_wgsl_document("ferres://app/Effect.wgsl"));
    assert!(crate::is_wgsl_document("file:///tmp/shader.WGSL"));
    assert!(!crate::is_wgsl_document("ferres://app/wgsl"));
    assert!(!crate::is_wgsl_document("ferres://app/dir.wgsl/Main.xaml"));

    let mut session = HotReloadSession::new();
    session
        .register_document_file(
            "ferres://app/Custom.wgsl".into(),
            std::path::PathBuf::from("/tmp/Custom.wgsl"),
            "@compute @workgroup_size(1) fn main() {}".into(),
        )
        .unwrap();
    assert!(session.sources().contains_key("ferres://app/Custom.wgsl"));
}
