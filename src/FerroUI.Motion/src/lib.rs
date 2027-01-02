//! Compositor-backed motion, timeline, spring physics, stagger, and scroll animation engine
//! for FerroUI.

pub mod animatable;
pub mod animation;
pub mod codegen;
pub mod compositor;
pub mod draggable;
pub mod eases;
pub mod effect_uniform_animation;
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
pub mod utils;
pub mod value;

pub use animatable::Animatable;
pub use animation::{default_base_for_property, MotionAnimation, MotionTarget, PropertyTrack};
pub use codegen::{
    export_animation_rust, export_animation_xaml, export_timeline_rust, export_timeline_xaml,
};
pub use compositor::{
    apply_values_to_visual, read_visual_property, scalar_track, start_brush_color_animation,
    start_on_elements, start_on_visuals, start_on_visuals_with_completion,
    start_timeline_on_visuals, write_visual_property, CompositorBinding, CompositorProperty,
};
pub use draggable::{DragAxisLock, DragBounds, DraggableOptions, MotionDraggable};
pub use eases::{ease_presets, ease_presets_slice, EaseMode, EasePreset, LinearStop, MotionEase};
pub use effect_uniform_animation::{
    AnimatedEffectUniformBinding, EffectUniformBufferSet, EffectUniformSlotRef,
    EffectUniformTarget, EffectUniformTrack, EffectUniformValue,
};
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
pub use utils::{
    clamp, damp, deg_to_rad, lerp, map_range, pad_end, pad_start, rad_to_deg, round_to,
    shuffle_seeded, snap, snap_to_list, split_text, wrap, TextSegment, TextSplitMode,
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

        // Verify full MotionTimeline compiles onto Compositor including Quaternion Orientation
        let mut tl = MotionTimeline::new("Seq");
        tl.add_animation(
            MotionAnimation::new("Slide", "Card")
                .with_duration(500.0)
                .with_track(scalar_track("x", 0.0, 100.0))
                .with_track(scalar_track("rotateY", 0.0, 45.0)),
            TimePosition::Absolute(0.0),
        )
        .add_animation(
            MotionAnimation::new("Fade", "Card")
                .with_duration(400.0)
                .with_track(scalar_track("opacity", 0.0, 1.0)),
            TimePosition::parse("*=0.5").unwrap(),
        );
        let mut map = BTreeMap::new();
        map.insert("Card".to_owned(), vec![visual.clone()]);
        let tl_binding =
            start_timeline_on_visuals(&compositor, &map, &tl, &MotionDefaults::default(), true);
        assert_eq!(tl_binding.active_property_count(), 3); // x + Orientation(rotateY) + opacity
        tl_binding.seek_ms(250.0);
        tl_binding.stop();

        // Verify CompositionScopedBatch completion handler stays detached and fires when ended
        let completed = std::rc::Rc::new(std::cell::Cell::new(0usize));
        let completed_clone = completed.clone();
        let empty_anim = MotionAnimation::new("EmptyBatch", "Container");
        let _batch_binding = start_on_visuals_with_completion(
            &compositor,
            std::slice::from_ref(&visual),
            &empty_anim,
            &MotionDefaults::default(),
            false,
            move || completed_clone.set(completed_clone.get() + 1),
        );
        compositor.commit();
        ferroui_base::threading::Dispatcher::ui_thread().run_jobs(None);
        assert_eq!(
            completed.get(),
            1,
            "scoped batch completion callback must remain subscribed and fire"
        );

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

        // Verify XML attribute and comment escaping plus TimePosition Rust literals
        let special = MotionAnimation::new("Card -- \"<A&B>\"-", "Border[Tag=\"A&B\"]")
            .with_duration(300.0)
            .with_track(PropertyTrack::to("Tag", MotionValue::Discrete("<\"1&2\">".into())));
        let escaped_xaml = export_animation_xaml(&special, &MotionDefaults::default());
        assert!(escaped_xaml.contains("Selector=\"Border[Tag=&quot;A&amp;B&quot;]\""));
        assert!(escaped_xaml.contains("Value=\"&lt;&quot;1&amp;2&quot;&gt;\""));
        let comment_line = escaped_xaml
            .lines()
            .find(|l| l.contains("<!-- Motion:"))
            .expect("comment line present");
        let comment_inner = comment_line
            .trim()
            .trim_start_matches("<!--")
            .trim_end_matches("-->");
        assert!(
            !comment_inner.contains("--"),
            "XML comment must not contain double hyphen: {comment_line}"
        );

        let mut tl = MotionTimeline::new("Escaped");
        tl.add_animation(special, TimePosition::Append)
            .add_label("Go", TimePosition::Stagger(StaggerSpec::step(50.0)));
        let rust_tl = export_timeline_rust(&tl);
        assert!(rust_tl.contains("TimePosition::Append"));
        assert!(rust_tl.contains("TimePosition::Stagger("));
        assert!(!rust_tl.contains("TimePosition::parse("));
    }

    #[test]
    fn utils_text_split_svg_path_and_duration_keyframes_work() {
        assert!((clamp(150.0, 0.0, 100.0) - 100.0).abs() < 1e-9);
        assert!((snap(62.0, 25.0) - 50.0).abs() < 1e-9);
        assert!((wrap(370.0, 0.0, 360.0) - 10.0).abs() < 1e-9);
        assert!((map_range(0.5, 0.0, 1.0, 100.0, 200.0) - 150.0).abs() < 1e-9);
        assert!(damp(0.0, 100.0, 10.0, 0.016) > 10.0);

        let words = split_text("FerroUI Motion\nStudio Engine", TextSplitMode::Words);
        assert_eq!(words.len(), 4);
        assert_eq!(words[2].line_index, 1);
        assert_eq!(words[2].text, "Studio");
        let chars = split_text("Hi UI", TextSplitMode::Chars);
        assert_eq!(chars.len(), 4);

        // SVG path parser (move + line + cubic + close)
        let svg_path = PathMotion::from_svg_path("M 0 0 L 100 0 C 100 50 50 100 0 100 Z");
        assert!(svg_path.total_length() > 300.0);
        let p_mid = svg_path.sample(0.15);
        assert!(p_mid.x > 0.0);

        // MotionValue::parse
        assert_eq!(MotionValue::parse("120px"), MotionValue::px(120.0));
        assert_eq!(MotionValue::parse("45deg"), MotionValue::deg(45.0));
        assert_eq!(MotionValue::parse("10, 20"), MotionValue::Vec2([10.0, 20.0]));
        assert!(matches!(MotionValue::parse("#4eb8d4"), MotionValue::Color(_)));

        // Duration-based sequential keyframes auto-normalize progress
        let mut k1 = MotionKeyframe::new(0.0, MotionValue::Number(50.0));
        k1.duration_ms = Some(200.0);
        let mut k2 = MotionKeyframe::new(0.0, MotionValue::Number(100.0));
        k2.duration_ms = Some(600.0);
        let spec = PropertyValueSpec::Keyframes(vec![k1, k2]);
        let resolved = spec.resolve_keyframes(&MotionValue::Number(0.0), 0, 1);
        assert_eq!(resolved.len(), 3); // inserted 0.0 base + 0.25 + 1.0
        assert!((resolved[1].progress - 0.25).abs() < 1e-6);
        assert!((resolved[2].progress - 1.0).abs() < 1e-6);
    }

    #[test]
    fn surgical_param_and_track_dirty_revert_and_timeline_codegen() {
        let mut engine = MotionEngine::new();
        let mut tl = MotionTimeline::new("Seq");
        tl.add_animation(
            MotionAnimation::new("Slide", "Card")
                .with_duration(500.0)
                .with_track(scalar_track("x", 0.0, 100.0))
                .with_track(scalar_track("rotateY", 0.0, 45.0)),
            TimePosition::Absolute(0.0),
        )
        .add_animation(
            MotionAnimation::new("Fade", "Card")
                .with_duration(400.0)
                .with_track(scalar_track("opacity", 0.0, 1.0)),
            TimePosition::parse("*=0.5").unwrap(),
        );
        engine.register_timeline(tl);
        engine.mark_saved();

        let tl_ref = MotionObjectRef::timeline("Seq");
        assert!(!engine.is_param_dirty(&tl_ref, Some(0), "duration"));
        engine.active.timelines[0].resize_entry(0, 800.0);
        assert!(engine.is_param_dirty(&tl_ref, Some(0), "duration"));
        assert!(engine.revert_param(&tl_ref, Some(0), "duration"));
        assert!(!engine.is_param_dirty(&tl_ref, Some(0), "duration"));

        // Verify left-edge resize preserves end timestamp
        assert!(engine.active.timelines[0].resize_entry_left(0, 100.0, 500.0));
        let spans = engine.active.timelines[0].resolve_spans();
        assert!((spans[0].start_ms - 100.0).abs() < 1e-3);
        assert!((spans[0].end_ms - 500.0).abs() < 1e-3);

        // Verify full timeline codegen includes tracks
        let rust_tl = export_timeline_rust(&engine.active.timelines[0]);
        assert!(rust_tl.contains("PropertyTrack::from_to(\"x\""));
        let xaml_tl = export_timeline_xaml(&engine.active.timelines[0]);
        assert!(xaml_tl.contains("TranslateTransform.X"));
    }

    #[test]
    fn stagger_o1_matches_batch_and_hot_paths_are_fast() {
        use std::time::Instant;

        // Verify O(1) evaluate() matches evaluate_all() across 1D and 2D grid configs
        let specs = [
            StaggerSpec::range(0.0, 500.0).with_from(StaggerOrigin::First),
            StaggerSpec::range(0.0, 500.0).with_from(StaggerOrigin::Center),
            StaggerSpec::range(0.0, 500.0).with_from(StaggerOrigin::Last),
            StaggerSpec::step(40.0).with_from(StaggerOrigin::Index(3)),
            StaggerSpec::range(0.0, 400.0)
                .with_grid(4, 3)
                .with_from(StaggerOrigin::Center),
            StaggerSpec::step(35.0)
                .with_grid(3, 3)
                .with_axis(Some(StaggerAxis::X))
                .with_from(StaggerOrigin::Random),
            StaggerSpec::range(10.0, 300.0)
                .with_grid(4, 3)
                .with_axis(Some(StaggerAxis::Y))
                .with_reversed(true)
                .with_jitter(12.0, 99),
        ];
        for spec in &specs {
            let n = 12;
            let all = spec.evaluate_all(n);
            for (i, expected) in all.iter().enumerate() {
                let single = spec.evaluate(i, n);
                assert!(
                    (single - expected).abs() < 1e-6,
                    "stagger mismatch at {i}: single={single} expected={expected}"
                );
            }
        }

        // Benchmark hot-path sampling (10k spring + 10k bezier + 10k irregular + 10k stagger)
        let spring = MotionEase::spring_perceived(0.45, 520.0);
        let bezier = MotionEase::cubic_bezier(0.22, 1.0, 0.36, 1.0);
        let irregular = MotionEase::irregular(12, 1.2, 42);
        let stagger = StaggerSpec::range(0.0, 700.0)
            .with_grid(4, 3)
            .with_from(StaggerOrigin::Center);
        let start = Instant::now();
        let mut acc = 0.0_f64;
        for i in 0..10_000 {
            let t = (i as f64) * 0.0001;
            acc += spring.eval(t) + bezier.eval(t) + irregular.eval(t) + stagger.evaluate(i % 12, 12);
        }
        let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
        assert!(acc.is_finite());
        assert!(
            elapsed_ms < 2000.0,
            "40k motion evaluations should complete rapidly in debug mode, took {elapsed_ms:.2} ms"
        );
    }
}
