//! Reusable native FerroUI visual Motion Editor crate.

pub mod ease_editor;
pub mod session;
pub mod theme;
pub mod timeline_canvas;
pub mod visual_editors;
pub mod workspace;

pub use ease_editor::{EaseCurveCanvas, EaseEditorPanel, EasePreviewStrip};
pub use session::{
    ActivePopup, GizmoMode, GizmoPose, GizmoSpace, MenuDrawerTab, MotionEditorSession,
    TimelineContextMenu,
};
pub use timeline_canvas::{MotionTimelineCanvas, TimelineCanvasEvent, TimelineCanvasRow};
pub use visual_editors::{
    MotionStatsHud, RandomEditorPanel, RandomGraphControl, ScrollEditorPanel,
    ScrollTriggerMapControl, StaggerEditorPanel, StaggerGraphControl, TransformGizmoOverlay,
};
pub use workspace::MotionEditorWorkspace;

use ferroui_motion::{
    LayoutTransitionSpec, LoopSpec, MotionAnimation, MotionEase, MotionEngine, MotionSetter,
    MotionTimeline, MotionValue, ParamValue, PropertyTrack, SpringConfig, StaggerSpec,
    TimePosition, TimingValue,
};

/// Builds a rich sample `MotionEngine` demonstrating setters, animations, multi-child timelines
/// with labels, stagger, spring physics, and layout FLIP transitions.
pub fn sample_studio_engine() -> MotionEngine {
    let mut engine = MotionEngine::new();

    engine.register_setter(
        MotionSetter::new("Scene colors", "Border#Stage")
            .with_property("--surface", MotionValue::color_hex("#1e293b"))
            .with_property("--accent", MotionValue::color_hex("#38bdf8"))
            .with_property("--highlight", MotionValue::color_hex("#f59e0b"))
            .with_property("--outline", MotionValue::color_hex("#0f172a")),
    );
    engine.register_setter(
        MotionSetter::new("Card pose", "Border#HeroCard")
            .with_property("x", MotionValue::Number(0.0))
            .with_property("y", MotionValue::Number(0.0))
            .with_property("opacity", MotionValue::Number(1.0)),
    );

    engine.register_animation(
        MotionAnimation::new("Spring badge pop", "Border#Badge")
            .with_duration(720.0)
            .with_ease(MotionEase::Spring(SpringConfig::perceived(0.55, 520.0)))
            .with_color(0xF5A623)
            .with_track(PropertyTrack::from_to(
                "scale",
                MotionValue::Number(0.6),
                MotionValue::Number(1.0),
            ))
            .with_track(PropertyTrack::from_to(
                "opacity",
                MotionValue::Number(0.0),
                MotionValue::Number(1.0),
            )),
    );

    let mut hero = MotionTimeline::new("Hero choreography").with_color(0x8F8C3B);
    hero.params.loop_spec = ParamValue::Override(LoopSpec::Infinite);

    let mut intro = MotionAnimation::new("Card entrance", "Border#HeroCard")
        .with_duration(1100.0)
        .with_ease(MotionEase::cubic_bezier(0.22, 1.0, 0.36, 1.0))
        .with_color(0x67C568)
        .with_track(PropertyTrack::from_to(
            "x",
            MotionValue::Number(-48.0),
            MotionValue::Number(0.0),
        ))
        .with_track(PropertyTrack::from_to(
            "y",
            MotionValue::Number(24.0),
            MotionValue::Number(0.0),
        ))
        .with_track(PropertyTrack::from_to(
            "rotate",
            MotionValue::Number(-6.0),
            MotionValue::Number(0.0),
        ))
        .with_track(PropertyTrack::from_to(
            "opacity",
            MotionValue::Number(0.0),
            MotionValue::Number(1.0),
        ));
    intro.params.delay = ParamValue::Override(TimingValue::Stagger(StaggerSpec::range(0.0, 240.0)));

    let shimmer = MotionAnimation::new("Accent sweep", "Border#Highlight")
        .with_duration(900.0)
        .with_ease(MotionEase::cubic_bezier(0.45, 0.0, 0.55, 1.0))
        .with_color(0x4EB8D4)
        .with_track(PropertyTrack::from_to(
            "x",
            MotionValue::Number(-120.0),
            MotionValue::Number(120.0),
        ))
        .with_track(PropertyTrack::from_to(
            "opacity",
            MotionValue::Number(0.25),
            MotionValue::Number(1.0),
        ));

    let settle = MotionAnimation::new("Spring settle", "Border#Badge")
        .with_duration(780.0)
        .with_ease(MotionEase::Spring(SpringConfig::perceived(0.45, 580.0)))
        .with_color(0x9D7CE8)
        .with_track(PropertyTrack::from_to(
            "scale",
            MotionValue::Number(0.85),
            MotionValue::Number(1.0),
        ))
        .with_track(PropertyTrack::from_to(
            "y",
            MotionValue::Number(16.0),
            MotionValue::Number(0.0),
        ));

    hero.add_animation(intro, TimePosition::Absolute(0.0))
        .add_label("Reveal", TimePosition::Absolute(700.0))
        .add_animation(
            shimmer,
            TimePosition::Label {
                name: "Reveal".into(),
                offset_ms: 0.0,
            },
        )
        .add_animation(settle, TimePosition::RelativeSub(250.0));

    engine.register_timeline(hero);
    engine.register_layout(LayoutTransitionSpec {
        id: "Cards grid reflow".into(),
        root_selector: "Grid#Cards".into(),
        duration_ms: 420.0,
        ease: MotionEase::cubic_bezier(0.22, 1.0, 0.36, 1.0),
        animate_scale: true,
    });
    engine.mark_saved();
    engine
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_base::input::{Key, KeyModifiers};

    #[test]
    fn session_shortcuts_control_playback_clamp_versions_and_gizmo() {
        let mut session = MotionEditorSession::new(sample_studio_engine());
        assert!(!session.playing);
        assert!(session.handle_key(Key::Space, KeyModifiers::NONE));
        assert!(session.playing);

        assert!(session.handle_key(Key::C, KeyModifiers::SHIFT));
        assert!(session.clamp_range_ms.is_some());

        assert!(session.handle_key(Key::D, KeyModifiers::NONE));
        assert_eq!(session.gizmo_mode, GizmoMode::Pivot);
        assert!(session.handle_key(Key::E, KeyModifiers::NONE));
        assert_eq!(session.gizmo_space, GizmoSpace::ThreeD);

        session.record_keyframe_at_playhead("x", MotionValue::Number(42.0));
        assert_eq!(session.engine.dirty_count(), 1);
        let ver = session.engine.create_version();
        assert_eq!(ver, "V1");
        assert!(session.handle_key(Key::D0, KeyModifiers::SHIFT));
        assert_eq!(session.engine.dirty_count(), 0);
        assert!(session.handle_key(Key::D1, KeyModifiers::SHIFT));
        assert_eq!(session.engine.dirty_count(), 1);

        // Live playhead sampling & gizmo sync
        session.clamp_range_ms = None;
        session.seek_ms(550.0);
        let live = session.sampled_active_properties();
        assert!(live.contains_key("x"));
        assert!(session.gizmo_pose.opacity > 0.0);

        // Parameter edits, inheritance toggle, children defaults, tween endpoints
        assert!(session.set_animation_param("duration", "1500 ms"));
        assert!(session.set_animation_param("composition", "blend"));
        session.toggle_param_inheritance("alternate");
        assert!(session.set_timeline_default("duration", "900 ms"));
        session.set_tween_endpoint("x", true, MotionValue::Number(64.0));

        // Keyframe copy/paste + jump to adjacent marker + add/duplicate/delete
        session.selected_property = Some("x".into());
        assert!(session.handle_key(Key::C, KeyModifiers::CONTROL));
        session.seek_ms(800.0);
        assert!(session.handle_key(Key::V, KeyModifiers::CONTROL));
        session.jump_to_adjacent_marker(false);
        let before_count = session.engine.active.timelines[0].entries.len();
        session.add_timeline_label();
        session.add_timeline_animation();
        assert_eq!(session.engine.active.timelines[0].entries.len(), before_count + 2);
        session.duplicate_selected_entry();
        assert_eq!(session.engine.active.timelines[0].entries.len(), before_count + 3);
        session.selected_property = None;
        assert!(session.handle_key(Key::Delete, KeyModifiers::NONE));
        assert_eq!(session.engine.active.timelines[0].entries.len(), before_count + 2);
    }

    #[cfg(feature = "render-smoke")]
    #[test]
    fn render_motion_editor_workspace_and_visual_editors_to_png() {
        use ferroui_base::layout::{HorizontalAlignment, Orientation, VerticalAlignment};
        use ferroui_base::media::imaging::{BitmapEncoderOptions, RenderTargetBitmap};
        use ferroui_base::platform::{IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl};
        use ferroui_base::styling::ThemeVariant;
        use ferroui_base::threading::Dispatcher;
        use ferroui_base::{
            CornerRadius, FerroLocator, LocatorExtensions, PixelSize, Ref, Thickness, Visual,
        };
        use ferroui_controls::testing::{TestServices, UnitTestApplication};
        use ferroui_controls::{Border, Control, StackPanel, Window};
        use ferroui_harfbuzz::HarfBuzzTextShaper;
        use ferroui_vello::{VelloOptions, VelloPlatform, VelloRenderingMode};
        use std::path::PathBuf;
        use std::rc::Rc;

        let _locator = FerroLocator::enter_scope();
        VelloPlatform::initialize_with_options(VelloOptions::with_rendering_mode(
            VelloRenderingMode::Cpu,
        ));
        FerroLocator::current_mutable()
            .bind::<dyn ITextShaperImpl>()
            .to_constant(Rc::new(HarfBuzzTextShaper::new()));
        let mut services = TestServices {
            render_interface: FerroLocator::current().get_service::<dyn IPlatformRenderInterface>(),
            font_manager_impl: FerroLocator::current().get_service::<dyn IFontManagerImpl>(),
            text_shaper_impl: FerroLocator::current().get_service::<dyn ITextShaperImpl>(),
            ..TestServices::styled_window()
        };
        services.theme = Some(Rc::new(|| {
            ferroui_themes_winui::WinUITheme::new().as_style()
        }));
        let _app = UnitTestApplication::start(services);
        ferroui_themes_winui::register_types();

        let out_dir = std::env::var_os("FERROUI_DESIGNER_RENDER_OUTPUT")
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::temp_dir().join("ferroui-motion-editor-renders"));
        std::fs::create_dir_all(&out_dir).unwrap();

        let render_control = |control: Ref<Control>, width: f64, height: f64, file_name: &str| {
            let window = Window::new();
            window.set_requested_theme_variant(Some(ThemeVariant::dark()));
            window.set_width(width);
            window.set_height(height);
            window.set_content(Some(Control::boxed(&control)));
            window.show();
            window.update_layout();
            Dispatcher::ui_thread().run_jobs(None);
            window.update_layout();
            let rtb = RenderTargetBitmap::new(PixelSize::new(width as i32, height as i32));
            let visual = window.clone().upcast::<Visual>();
            rtb.render(&visual);
            let out_path = out_dir.join(file_name);
            rtb.save_to_file(
                out_path.to_str().unwrap(),
                &BitmapEncoderOptions::Png(Default::default()),
            )
            .unwrap();
            let bytes = std::fs::read(&out_path).unwrap();
            assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
            rtb.dispose();
            window.close();
            window.set_content(None);
        };

        // 1. Full MotionEditorWorkspace with sample stage + expanded keyframes + gizmo + stats HUD
        let ws = MotionEditorWorkspace::new(sample_studio_engine());
        {
            let session = ws.session();
            let mut s = session.borrow_mut();
            s.seek_ms(560.0);
            s.expanded_entries.insert(0);
            s.selected_entry_index = Some(0);
            s.selected_property = Some("x".into());
            s.show_stats = true;
            s.gizmo_space = GizmoSpace::ThreeD;
            s.engine.push_undo_checkpoint();
            s.record_keyframe_at_playhead("x", MotionValue::Number(-12.0));
            s.sync_gizmo_from_playhead();
        }
        // Sample stage preview card
        let stage_card = Border::new();
        stage_card.set_width(320.0);
        stage_card.set_height(180.0);
        stage_card.set_horizontal_alignment(HorizontalAlignment::Center);
        stage_card.set_vertical_alignment(VerticalAlignment::Center);
        stage_card.set_corner_radius(CornerRadius::uniform(12.0));
        stage_card.set_background(Some(theme::brush(0xFF1E_293B)));
        stage_card.set_border_brush(Some(theme::brush(0xFF38_BDF8)));
        stage_card.set_border_thickness(Thickness::uniform(1.5));
        stage_card.set_padding(Thickness::uniform(18.0));
        let card_stack = StackPanel::new();
        card_stack.set_spacing(6.0);
        card_stack
            .children()
            .add(theme::studio_heading("Hero Compositor Card").upcast::<Control>());
        card_stack.children().add(
            theme::studio_label("Compositor-driven translation, rotation & spring settle", 11.0, theme::TEXT_SECONDARY)
                .upcast::<Control>(),
        );
        stage_card.set_child(Some(card_stack.upcast::<Control>()));
        ws.set_stage_content(Some(stage_card.upcast::<Control>()));
        ws.refresh();
        render_control(ws.control(), 1280.0, 780.0, "motion-editor-workspace.png");

        // 2. Ease & Spring Studio popup over live workspace
        ws.open_popup(ActivePopup::EaseEditor {
            ease: MotionEase::Spring(SpringConfig::perceived(0.5, 628.0)),
            target_label: "Spring settle".into(),
        });
        render_control(ws.control(), 1280.0, 780.0, "motion-editor-ease-studio.png");

        // 3. Dedicated Visual Editors Trio (Stagger + Random + Scroll Trigger)
        let trio_frame = Border::new();
        trio_frame.set_background(Some(theme::brush(theme::BG_CHROME)));
        trio_frame.set_padding(Thickness::uniform(16.0));
        let trio = StackPanel::new();
        trio.set_orientation(Orientation::Horizontal);
        trio.set_spacing(14.0);
        trio.children().add(
            StaggerEditorPanel::new(StaggerSpec::range(0.0, 700.0).with_from(ferroui_motion::StaggerOrigin::Center))
                .control(),
        );
        trio.children().add(
            RandomEditorPanel::new(ferroui_motion::RandomSpec::new(-80.0, 80.0).with_seed(Some(42)))
                .control(),
        );
        trio.children().add(
            ScrollEditorPanel::new(ferroui_motion::ScrollTrigger::default()).control(),
        );
        trio_frame.set_child(Some(trio.upcast::<Control>()));
        render_control(trio_frame.upcast::<Control>(), 886.0, 496.0, "motion-editor-visual-tools.png");
    }
}
