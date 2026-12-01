//! Compositor-backed motion, timeline, spring physics, stagger, and scroll animation engine
//! for FerroUI.

pub mod animatable;
pub mod animation;
pub mod codegen;
pub mod compositor;
pub mod draggable;
pub mod eases;
pub mod engine;
pub mod layout;
pub mod path;
pub mod random;
pub mod scope;
pub mod scroll;
pub mod setter;
pub mod spring;
pub mod stagger;
pub mod timeline;
pub mod timer;
pub mod value;

pub use animatable::Animatable;
pub use animation::{default_base_for_property, MotionAnimation, MotionTarget, PropertyTrack};
pub use codegen::{export_animation_rust, export_animation_xaml, export_timeline_rust};
pub use compositor::{
    apply_values_to_visual, read_visual_property, scalar_track, start_on_elements,
    start_on_visuals, write_visual_property, CompositorBinding, CompositorProperty,
};
pub use draggable::{DragAxisLock, DragBounds, DraggableOptions, MotionDraggable};
pub use eases::{ease_presets, EaseMode, EasePreset, LinearStop, MotionEase};
pub use engine::{
    MotionEngine, MotionObjectKind, MotionObjectRef, MotionSnapshot, MotionStats, MotionVersion,
};
pub use layout::{FlipDelta, LayoutAnimator, LayoutTransitionSpec};
pub use path::{DrawablePath, MorphPath, PathMotion, PathPoint, PathPose};
pub use random::RandomSpec;
pub use scope::{MotionScope, ScopeMediaContext};
pub use scroll::{ScrollAxis, ScrollEvaluation, ScrollSyncMode, ScrollThreshold, ScrollTrigger, ThresholdPair};
pub use setter::MotionSetter;
pub use spring::{perceived_to_physics, physics_to_perceived, SpringConfig, SpringMode};
pub use stagger::{StaggerAxis, StaggerOrigin, StaggerRange, StaggerSpec};
pub use timeline::{MotionTimeline, ResolvedEntrySpan, TimePosition, TimelineEntry};
pub use timer::{
    evaluate_iteration_progress, AutoplayMode, LoopSpec, MotionDefaults, MotionTimer, ParamValue,
    PlaybackParams, PlaybackState, ResolvedPlaybackParams, TimingValue,
};
pub use value::{
    CompositionMode, MotionColor, MotionKeyframe, MotionValue, PropertyValueSpec, RelativeOp,
    ValueModifier, ValueUnit,
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn all_ease_presets_evaluate_finitely_and_hit_endpoints() {
        let presets = ease_presets();
        assert_eq!(presets.len(), 44);
        for preset in &presets {
            let start = preset.ease.eval(0.0);
            let mid = preset.ease.eval(0.5);
            let end = preset.ease.eval(1.0);
            assert!(start.is_finite(), "preset {} start not finite", preset.id);
            assert!(mid.is_finite(), "preset {} mid not finite", preset.id);
            assert!(end.is_finite(), "preset {} end not finite", preset.id);
            if !matches!(preset.ease, MotionEase::Steps { .. }) {
                assert!((start - 0.0).abs() < 1e-3, "preset {} start={start}", preset.id);
            }
            assert!((end - 1.0).abs() < 1e-2, "preset {} end={end}", preset.id);
        }
    }

    #[test]
    fn spring_perceived_and_physics_roundtrip_and_stretch() {
        let spring = SpringConfig::perceived(0.45, 500.0);
        assert!(spring.damping_ratio() < 1.0);
        let (bounce, dur) = physics_to_perceived(spring.mass, spring.stiffness, spring.damping);
        assert!((bounce - 0.45).abs() < 1e-3);
        assert!((dur - 500.0).abs() < 1e-2);

        let stretched = spring.stretch(900.0);
        assert!((stretched.settling_duration_ms() - 900.0).abs() < 25.0);
        assert!((stretched.sample_normalized(0.0)).abs() < 1e-6);
        assert!((stretched.sample_normalized(1.0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn stagger_supports_1d_range_center_and_2d_grid() {
        let linear = StaggerSpec::range(0.0, 200.0).with_from(StaggerOrigin::Center);
        let vals = linear.evaluate_all(5);
        assert_eq!(vals.len(), 5);
        assert!((vals[2] - 0.0).abs() < 1e-6);
        assert!((vals[0] - 200.0).abs() < 1e-6);
        assert!((vals[4] - 200.0).abs() < 1e-6);

        let grid = StaggerSpec::step(50.0)
            .with_grid(3, 3)
            .with_from(StaggerOrigin::Center);
        let grid_vals = grid.evaluate_all(9);
        assert!((grid_vals[4] - 0.0).abs() < 1e-6); // center cell
        assert!(grid_vals[0] > grid_vals[1]); // corner further than edge
    }

    #[test]
    fn seeded_random_is_deterministic_and_respects_decimals() {
        let spec = RandomSpec::new(-50.0, 50.0)
            .with_decimals(2)
            .with_seed(Some(777));
        let a = spec.preview_samples(8);
        let b = spec.preview_samples(8);
        assert_eq!(a, b);
        for v in a {
            assert!((-50.0..=50.0).contains(&v));
            assert!(((v * 100.0).round() - v * 100.0).abs() < 1e-6);
        }
    }

    #[test]
    fn timeline_resolves_labels_relative_positions_and_blend_composition() {
        let mut tl = MotionTimeline::new("Hero sequence");
        let a1 = MotionAnimation::new("Slide in", "Border#Card")
            .with_duration(400.0)
            .with_ease(MotionEase::LinearSimple())
            .with_track(PropertyTrack::from_to(
                "x",
                MotionValue::Number(0.0),
                MotionValue::Number(100.0),
            ));
        let mut a2 = MotionAnimation::new("Nudge", "Border#Card")
            .with_duration(400.0)
            .with_ease(MotionEase::LinearSimple())
            .with_track(PropertyTrack::from_to(
                "x",
                MotionValue::Number(0.0),
                MotionValue::Number(20.0),
            ));
        a2.params.composition = ParamValue::Override(CompositionMode::Blend);

        tl.add_animation(a1, TimePosition::Absolute(0.0))
            .add_label("Mid", TimePosition::Absolute(200.0))
            .add_animation(a2, TimePosition::Label {
                name: "Mid".into(),
                offset_ms: 0.0,
            });

        let spans = tl.resolve_spans();
        assert_eq!(spans.len(), 3);
        assert_eq!(spans[0].start_ms, 0.0);
        assert_eq!(spans[0].end_ms, 400.0);
        assert!(spans[1].is_label);
        assert_eq!(spans[1].start_ms, 200.0);
        assert_eq!(spans[2].start_ms, 200.0);
        assert_eq!(spans[2].end_ms, 600.0);

        // At t=400ms: a1 is at 100, a2 is halfway (10), blended sum = 110.
        let frame = tl.sample_at(400.0, &MotionDefaults::default());
        let x = frame
            .get(&("Border#Card".into(), "x".into()))
            .and_then(MotionValue::as_f64)
            .unwrap();
        assert!((x - 110.0).abs() < 1e-3, "expected 110, got {x}");

        // Rename label updates dependent entries.
        assert!(tl.rename_label("Mid", "Cover"));
        assert_eq!(
            tl.entries[2].position(),
            &TimePosition::Label {
                name: "Cover".into(),
                offset_ms: 0.0
            }
        );
    }

    #[test]
    fn engine_versions_dirty_tracking_undo_and_revert() {
        let mut engine = MotionEngine::new();
        engine.register_animation(
            MotionAnimation::new("Card pop", "Border#Card")
                .with_duration(500.0)
                .with_track(scalar_track("opacity", 0.0, 1.0)),
        );
        engine.mark_saved();
        assert_eq!(engine.dirty_count(), 0);

        engine.push_undo_checkpoint();
        engine.active.animations[0].params.duration =
            ParamValue::Override(TimingValue::Number(900.0));
        assert_eq!(engine.dirty_count(), 1);
        let v1 = engine.create_version();
        assert_eq!(v1, "V1");

        // Switch back to SAVED baseline
        assert!(engine.select_version(0));
        assert_eq!(engine.dirty_count(), 0);

        // Switch to V1 comparison version
        assert!(engine.select_version(1));
        assert_eq!(engine.dirty_count(), 1);

        // Revert single object
        assert!(engine.revert_object(&MotionObjectRef::animation("Card pop")));
        assert_eq!(engine.dirty_count(), 0);

        // Undo restores dirty state
        assert!(engine.undo());
        assert_eq!(engine.dirty_count(), 1);
    }

    #[test]
    fn scroll_trigger_layout_flip_path_and_draggable_work_deterministically() {
        let scroll = ScrollTrigger::default();
        let eval_start = scroll.evaluate(0.0, 600.0, 600.0, 200.0);
        assert!((eval_start.progress - 0.0).abs() < 1e-6);
        let eval_mid = scroll.evaluate(400.0, 600.0, 600.0, 200.0);
        assert!((eval_mid.progress - 0.5).abs() < 1e-6);
        let eval_end = scroll.evaluate(800.0, 600.0, 600.0, 200.0);
        assert!((eval_end.progress - 1.0).abs() < 1e-6);

        let mut flip = LayoutAnimator::new("Grid", "Grid#Cards");
        let mut before = BTreeMap::new();
        before.insert("a".into(), ferroui_base::Rect::new(0.0, 0.0, 100.0, 50.0));
        flip.record(before);
        let mut after = BTreeMap::new();
        after.insert("a".into(), ferroui_base::Rect::new(120.0, 40.0, 200.0, 50.0));
        let deltas = flip.compute_deltas(&after);
        let d = deltas.get("a").unwrap();
        assert!((d.dx - -120.0).abs() < 1e-6);
        assert!((d.scale_x - 0.5).abs() < 1e-6);

        let path = PathMotion::from_points(vec![
            PathPoint::new(0.0, 0.0),
            PathPoint::new(100.0, 0.0),
            PathPoint::new(100.0, 100.0),
        ]);
        let pose = path.sample(0.25);
        assert!((pose.x - 50.0).abs() < 1e-6);
        assert!((pose.angle_deg - 0.0).abs() < 1e-6);

        let mut drag = MotionDraggable::new(DraggableOptions {
            snap_x: Some(50.0),
            snap_y: Some(50.0),
            ..Default::default()
        });
        drag.begin_drag();
        drag.update_drag(62.0, 18.0, 0.016);
        let (tx, ty) = drag.end_drag();
        assert_eq!((tx % 50.0).abs(), 0.0);
        assert_eq!((ty % 50.0).abs(), 0.0);
    }

    #[test]
    fn compiles_and_scrubs_live_compositor_visual_animations() {
        use ferroui_base::rendering::composition::Compositor;
        use ferroui_base::rendering::{IRenderLoop, IRenderLoopTask};
        use ferroui_base::FerroLocator;
        use std::rc::Rc;
        use std::sync::Arc;

        struct TestRenderLoop;
        impl IRenderLoop for TestRenderLoop {
            fn runs_in_background(&self) -> bool {
                false
            }
            fn add(&self, _: Arc<dyn IRenderLoopTask>) {}
            fn remove(&self, _: &Arc<dyn IRenderLoopTask>) {}
            fn wakeup(&self) {}
        }

        let _scope = FerroLocator::enter_scope();
        let render_loop: Arc<dyn IRenderLoop> = Arc::new(TestRenderLoop);
        FerroLocator::current_mutable()
            .bind::<Arc<dyn IRenderLoop>>()
            .to_constant(Rc::new(render_loop));

        let compositor = Compositor::new(None, true);
        let visual = compositor.create_container_visual();
        visual.set_opacity(0.0);

        let anim = MotionAnimation::new("Fade & Slide", "Container")
            .with_duration(600.0)
            .with_ease(MotionEase::cubic_bezier(0.25, 0.1, 0.25, 1.0))
            .with_track(scalar_track("opacity", 0.0, 1.0))
            .with_track(scalar_track("x", 0.0, 120.0))
            .with_track(scalar_track("rotate", 0.0, 90.0));

        let binding = start_on_visuals(
            &compositor,
            std::slice::from_ref(&visual),
            &anim,
            &MotionDefaults::default(),
            true,
        );
        assert_eq!(binding.active_property_count(), 3);
        assert!(binding.is_paused());
        binding.seek_ms(300.0);
        assert!((binding.controller.progress() - 0.5).abs() < 1e-3);
        binding.play();
        assert!(!binding.is_paused());
        binding.set_playback_rate(0.25);
        assert!((binding.playback_rate() - 0.25).abs() < 1e-4);

        // Verify natural spring animation compiles cleanly onto compositor too
        let spring_anim = MotionAnimation::new("Spring Pop", "Container")
            .with_ease(MotionEase::spring_perceived(0.45, 500.0))
            .with_track(scalar_track("scale", 0.5, 1.0))
            .with_track(scalar_track("y", 40.0, 0.0));
        let spring_binding = start_on_visuals(
            &compositor,
            std::slice::from_ref(&visual),
            &spring_anim,
            &MotionDefaults::default(),
            true,
        );
        assert_eq!(spring_binding.active_property_count(), 2);

        spring_binding.stop();
        binding.stop();
        let _ = Rc::strong_count(&visual);
    }

    #[test]
    fn codegen_produces_valid_rust_and_xaml() {
        let anim = MotionAnimation::new("Card Reveal", "Border#Card")
            .with_duration(800.0)
            .with_ease(MotionEase::cubic_bezier(0.22, 1.0, 0.36, 1.0))
            .with_track(scalar_track("opacity", 0.0, 1.0))
            .with_track(scalar_track("y", 24.0, 0.0));
        let rust = export_animation_rust(&anim, &MotionDefaults::default());
        assert!(rust.contains("MotionAnimation::new(\"Card Reveal\", \"Border#Card\")"));
        assert!(rust.contains("cubic_bezier"));
        let xaml = export_animation_xaml(&anim, &MotionDefaults::default());
        assert!(xaml.contains("<Style Selector=\"Border#Card\">"));
        assert!(xaml.contains("<KeyFrame Cue=\"0%\">"));
        assert!(xaml.contains("<KeyFrame Cue=\"100%\">"));
    }
}
