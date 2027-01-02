//! Unit tests for sub-millisecond stateful artboard hot reload across DesignerSession
//! (XAML + RSX + WGSL shaders) and PreviewStageBoard multi-artboard stages.

use crate::{
    DesignerSession, PreviewEnvironment, PreviewFlowDirection, PreviewHostOptions,
    PreviewStageBoard, PreviewStageConfiguration, PreviewStageSource, PreviewStatus, PreviewTheme,
};
use ferroui_base::threading::Dispatcher;
use ferroui_base::{Ref, Vector};
use ferroui_controls::presenters::{ContentPresenter, ScrollContentPresenter};
use ferroui_controls::primitives::RangeBase;
use ferroui_controls::templates::FuncControlTemplate;
use ferroui_controls::testing::{TestServices, UnitTestApplication};
use ferroui_controls::{
    CheckBox, ContentControl, Control, ListBox, ScrollViewer, Slider, StackPanel, TextBlock,
    TextBox, Window,
};
use ferroui_designer_core::Document;
use ferroui_markup_xaml::FromXamlObject;
use ferroui_rendering_contracts::media::effects::shader_hot_reload::{
    ShaderHotReloadRegistry, ShaderTargetId,
};

fn install_scroll_template(scroll: &Ref<ScrollViewer>) {
    let template = FuncControlTemplate::for_type::<ScrollViewer>(|_control, scope| {
        let presenter = ScrollContentPresenter::new();
        presenter.set_name(Some("PART_ContentPresenter".into()));
        scope.register(
            "PART_ContentPresenter",
            presenter.clone().upcast::<ferroui_base::FerroObject>(),
        );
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
fn designer_artboard_patches_xaml_in_place_preserving_live_controls_scroll_and_selection() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    ferroui_controls::register_types();
    ferroui_markup_xaml::register_types();
    ferroui_markup_xaml_loader::FerroRuntimeXamlLoader::register();

    let source = r#"<StackPanel xmlns="https://github.com/ferroui" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml" Spacing="4">
        <TextBlock Name="Title" Text="Initial"/>
        <ScrollViewer Name="Scroller" Height="80"><Border Width="120" Height="600"/></ScrollViewer>
        <TextBox Name="Editor"/>
        <ListBox Name="Items"><x:String>One</x:String><x:String>Two</x:String><x:String>Three</x:String></ListBox>
        <CheckBox Name="Flag"/>
        <Slider Name="Level" Minimum="0" Maximum="100"/>
    </StackPanel>"#;

    let window = Window::new();
    let host = ContentControl::new();
    window.set_content(Some(Control::boxed(&host.clone().upcast::<Control>())));

    let mut session = DesignerSession::new(source, host.clone()).unwrap();
    assert!(matches!(session.preview_status(), PreviewStatus::Ready { .. }));

    let root = Ref::<StackPanel>::from_xaml_object(&host.content().unwrap()).unwrap();
    let title = root.children().get(0).cast::<TextBlock>().unwrap();
    let scroller = root.children().get(1).cast::<ScrollViewer>().unwrap();
    let editor = root.children().get(2).cast::<TextBox>().unwrap();
    let list_box = root.children().get(3).cast::<ListBox>().unwrap();
    let check_box = root.children().get(4).cast::<CheckBox>().unwrap();
    let slider = root.children().get(5).cast::<Slider>().unwrap();

    install_scroll_template(&scroller);
    window.show();
    Dispatcher::ui_thread().run_jobs(None);
    window.update_layout();

    // Select Title node in DesignerSession and mutate live interactive state inside the artboard.
    let title_node_id = session
        .document()
        .ast()
        .elements()
        .find(|n| n.xaml_name() == Some("Title"))
        .unwrap()
        .id;
    session.select([title_node_id]);

    scroller.set_offset(Vector::new(0.0, 120.0));
    editor.set_text(Some("live draft"));
    editor.set_caret_index(4);
    editor.set_selection_start(0);
    editor.set_selection_end(4);
    list_box.set_selected_index(2);
    check_box.set_is_checked(Some(true));
    slider.set_value(RangeBase::value_property(), 72.0);

    // Edit literal attributes: must patch live controls in place!
    let edited = source
        .replace(r#"Spacing="4""#, r#"Spacing="14""#)
        .replace(r#"Text="Initial""#, r#"Text="Patched Live""#);
    let update = session.update_source(edited);
    assert!(update.valid);
    assert!(matches!(session.preview_status(), PreviewStatus::Ready { .. }));
    assert!(
        session.last_reload_patched_in_place(),
        "literal artboard edit should patch live control tree in place"
    );

    // Exact same live controls survived!
    let after_root = Ref::<StackPanel>::from_xaml_object(&host.content().unwrap()).unwrap();
    assert!(after_root.ptr_eq(&root));
    assert!(after_root.children().get(0).ptr_eq(&title.clone().upcast::<Control>()));
    assert!(after_root.children().get(1).ptr_eq(&scroller.clone().upcast::<Control>()));
    assert!(after_root.children().get(2).ptr_eq(&editor.clone().upcast::<Control>()));
    assert_eq!(root.spacing(), 14.0);
    assert_eq!(title.text().as_deref(), Some("Patched Live"));

    // All live interactive state + designer selection survived!
    assert_eq!(session.selection(), &[title_node_id]);
    assert_eq!(scroller.offset().y, 120.0);
    assert_eq!(editor.text().as_deref(), Some("live draft"));
    assert_eq!(list_box.selected_index(), 2);
    assert_eq!(check_box.is_checked(), Some(true));
    assert_eq!(slider.value(), 72.0);

    // Live WGSL shader reload repaints artboard without tearing down controls!
    let shader_target = ShaderTargetId::Named("designer-artboard-test".into());
    struct ClearGuard(ShaderTargetId);
    impl Drop for ClearGuard {
        fn drop(&mut self) {
            ShaderHotReloadRegistry::clear(&self.0);
        }
    }
    let _clear = ClearGuard(shader_target.clone());
    assert!(!session.sync_shader_reloads());
    ShaderHotReloadRegistry::install(shader_target, "// dummy");
    assert!(session.sync_shader_reloads());
    assert!(!session.sync_shader_reloads());
    let still_root = Ref::<StackPanel>::from_xaml_object(&host.content().unwrap()).unwrap();
    assert!(still_root.ptr_eq(&root));

    window.close();
}

#[test]
fn designer_artboard_patches_rsx_source_edits_in_place() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    ferroui_controls::register_types();
    ferroui_markup_xaml::register_types();
    ferroui_markup_xaml_loader::FerroRuntimeXamlLoader::register();

    let rsx_v1 = r#"fn view() {
    rsx! {
        StackPanel {
            spacing: 6.0,
            TextBlock { name: "Heading", text: "RSX V1" }
        }
    }
}
"#;
    let host = ContentControl::new();
    let mut session = DesignerSession::with_rust_source(
        rsx_v1,
        host.clone(),
        "file:///workspace/src/view.rs".into(),
    )
    .unwrap();
    assert!(matches!(session.preview_status(), PreviewStatus::Ready { .. }));
    let root = Ref::<StackPanel>::from_xaml_object(&host.content().unwrap()).unwrap();
    let heading = root.children().get(0).cast::<TextBlock>().unwrap();
    assert_eq!(heading.text().as_deref(), Some("RSX V1"));

    let rsx_v2 = rsx_v1
        .replace("spacing: 6.0", "spacing: 18.0")
        .replace("RSX V1", "RSX V2");
    let update = session.update_source(rsx_v2);
    assert!(update.valid);
    assert!(matches!(session.preview_status(), PreviewStatus::Ready { .. }));
    assert!(session.last_reload_patched_in_place());

    let after_root = Ref::<StackPanel>::from_xaml_object(&host.content().unwrap()).unwrap();
    assert!(after_root.ptr_eq(&root));
    assert_eq!(root.spacing(), 18.0);
    assert_eq!(heading.text().as_deref(), Some("RSX V2"));
}

#[test]
fn preview_stage_board_preserves_live_controls_across_theme_toggle_literal_edits_and_shaders() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    ferroui_controls::register_types();
    ferroui_markup_xaml::register_types();
    ferroui_markup_xaml_loader::FerroRuntimeXamlLoader::register();

    let uri = "ferres://stages/Card.xaml";
    let v1 = r#"<StackPanel xmlns="https://github.com/ferroui" Spacing="4">
        <TextBlock Name="Label" Text="Stage V1"/>
        <CheckBox Name="Toggle"/>
    </StackPanel>"#;
    let doc1 = Document::new(v1).unwrap();

    let mut board = PreviewStageBoard::new();
    let options = PreviewHostOptions::default();
    board
        .sync_sources(
            uri,
            vec![PreviewStageSource {
                uri: uri.into(),
                document: doc1.clone(),
                pending: false,
            }],
            options.clone(),
            1,
        )
        .unwrap();

    let config = PreviewStageConfiguration::new(
        "Light",
        uri,
        PreviewEnvironment {
            width: 320.0,
            height: 240.0,
            theme: PreviewTheme::Light,
            flow_direction: PreviewFlowDirection::LeftToRight,
        },
    );
    let stage_id = board.add(config.clone()).unwrap();

    let find_live = |board: &PreviewStageBoard| -> (Ref<StackPanel>, Ref<TextBlock>, Ref<CheckBox>) {
        let stage_root = board.control(stage_id).unwrap();
        let mut stack = vec![stage_root.upcast::<ferroui_base::StyledElement>()];
        let mut panel = None;
        while let Some(el) = stack.pop() {
            if let Some(sp) = el.cast::<StackPanel>() {
                if sp.children().count() >= 2
                    && sp
                        .children()
                        .get(0)
                        .cast::<TextBlock>()
                        .and_then(|tb| tb.name())
                        .as_deref()
                        == Some("Label")
                {
                    panel = Some(sp);
                    break;
                }
            }
            stack.extend(el.logical_children().to_vec());
        }
        let sp = panel.expect("stage StackPanel");
        let label = sp.children().get(0).cast::<TextBlock>().unwrap();
        let toggle = sp.children().get(1).cast::<CheckBox>().unwrap();
        (sp, label, toggle)
    };

    let (panel1, label1, toggle1) = find_live(&board);
    toggle1.set_is_checked(Some(true));

    // 1. Theme + FlowDirection toggle updates stage IN PLACE without destroying controls!
    let mut dark_rtl = config.clone();
    dark_rtl.environment.theme = PreviewTheme::Dark;
    dark_rtl.environment.flow_direction = PreviewFlowDirection::RightToLeft;
    board.update(stage_id, dark_rtl).unwrap();

    let (panel2, label2, toggle2) = find_live(&board);
    assert!(panel2.ptr_eq(&panel1), "theme toggle must not recreate stage control tree");
    assert!(label2.ptr_eq(&label1));
    assert!(toggle2.ptr_eq(&toggle1));
    assert_eq!(toggle2.is_checked(), Some(true));

    // 2. Literal source edit patches the live stage IN PLACE without losing interactive state!
    let mut doc2 = doc1;
    doc2.update_source(
        "Edit literal",
        v1.replace("Stage V1", "Stage V2").replace(r#"Spacing="4""#, r#"Spacing="10""#),
    );
    board
        .sync_sources(
            uri,
            vec![PreviewStageSource {
                uri: uri.into(),
                document: doc2.clone(),
                pending: false,
            }],
            options.clone(),
            1,
        )
        .unwrap();

    let (panel3, label3, toggle3) = find_live(&board);
    assert!(panel3.ptr_eq(&panel1), "literal edit must patch stage in place");
    assert!(label3.ptr_eq(&label1));
    assert_eq!(panel3.spacing(), 10.0);
    assert_eq!(label3.text().as_deref(), Some("Stage V2"));
    assert_eq!(toggle3.is_checked(), Some(true));

    // 3. Structural stage edit rebuilds the stage while preserving interactive CheckBox state!
    let mut doc3 = doc2;
    doc3.update_source(
        "Add sibling",
        v1.replace(
            "</StackPanel>",
            r#"<TextBlock Text="Extra"/></StackPanel>"#,
        ),
    );
    board
        .sync_sources(
            uri,
            vec![PreviewStageSource {
                uri: uri.into(),
                document: doc3,
                pending: false,
            }],
            options,
            1,
        )
        .unwrap();
    let (panel4, _, toggle4) = find_live(&board);
    assert!(!panel4.ptr_eq(&panel1), "structural edit rebuilds stage");
    assert_eq!(toggle4.is_checked(), Some(true), "interactive state survives structural stage rebuild");

    // 4. WGSL shader reload repaints all stages without rebuilding them!
    let target = ShaderTargetId::Named("stage-board-test".into());
    struct ClearGuard(ShaderTargetId);
    impl Drop for ClearGuard {
        fn drop(&mut self) {
            ShaderHotReloadRegistry::clear(&self.0);
        }
    }
    let _clear = ClearGuard(target.clone());
    assert!(!board.sync_shader_reloads());
    ShaderHotReloadRegistry::install(target, "// stage shader edit");
    assert!(board.sync_shader_reloads());
    assert!(!board.sync_shader_reloads());
    let (panel5, _, _) = find_live(&board);
    assert!(panel5.ptr_eq(&panel4));
}
