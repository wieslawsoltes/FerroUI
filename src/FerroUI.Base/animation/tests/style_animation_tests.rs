use crate::media::MediaObjectExt;
use super::*;
use crate::animation::{Animation, FillMode, KeyFrame};
use crate::controls::ResourceKey;
use crate::data::core::Value;
use crate::data::model::Model;
use crate::data::{BindingBase, ReflectionBinding};
use crate::reactive::{LightweightSubject, Observable};
use crate::styling::{ControlTheme, Selectors, Setter, SetterValue, Style};

fn create_opacity_animation(from: SetterValue, to: SetterValue) -> Ref<Animation> {
    let animation = Animation::new();
    animation.set_duration(seconds(1.0));
    animation.set_fill_mode(FillMode::Both);
    animation.children().add(KeyFrame::with_key_time(
        seconds(0.0),
        [Setter::with_value(Visual::opacity_property(), from) as _],
    ));
    animation.children().add(KeyFrame::with_key_time(
        seconds(1.0),
        [Setter::with_value(Visual::opacity_property(), to) as _],
    ));
    animation
}

#[test]
fn brush_curve_samples_match_preview_playback() {
    use crate::media::{immutable::ImmutableSolidColorBrush, Color};

    let animation = Animation::new();
    animation.set_duration(seconds(2.0));
    for (time, color) in [(0.0, Color::from_rgb(0, 0, 0)), (2.0, Color::from_argb(128, 255, 128, 64))] {
        let brush: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(color));
        animation.children().add(KeyFrame::with_key_time(
            seconds(time),
            [Setter::new(Border::background_property(), Some(brush)) as _],
        ));
    }
    let target = Border::new();
    let samples = animation
        .sample_track_for_preview(&target, Border::background_property().as_property(), &[0.5])
        .unwrap();
    let brush = samples[0].downcast_ref::<Option<Rc<dyn IBrush>>>().unwrap().as_ref().unwrap();
    let sampled = brush.as_solid_color_brush().unwrap().color();
    assert_eq!(sampled, Color::from_argb(192, 188, 92, 44));
    assert!(target.background().is_none());

    let clock = TestClock::new();
    let preview = animation.apply_for_preview(&target, Some(clock.as_clock()), None);
    clock.step(SignedDuration::ZERO);
    clock.step(seconds(1.0));
    assert_eq!(target.background().unwrap().as_solid_color_brush().unwrap().color(), sampled);
    preview.dispose();
}

#[test]
fn animation_preview_final_fill_preserves_live_binding_until_disposal() {
    let animation = create_opacity_animation(
        SetterValue::Value(Rc::new(1.0_f64)),
        SetterValue::Value(Rc::new(0.0_f64)),
    );
    let target = Border::new();
    let source = Rc::new(LightweightSubject::<f64>::new());
    let binding = target.bind(
        Visual::opacity_property(),
        source.clone(),
        crate::data::BindingPriority::LocalValue,
    );
    source.on_next(0.8);
    let clock = TestClock::new();
    let applied = animation.apply_for_preview(&target, Some(clock.as_clock()), None);
    clock.step(SignedDuration::ZERO);
    clock.step(seconds(1.0));
    assert_eq!(target.opacity(), 0.0);
    assert!(target.has_local_value_binding(Visual::opacity_property().as_property()));
    source.on_next(0.6);
    assert_eq!(
        target.opacity(),
        0.0,
        "Forward fill remains a preview layer"
    );
    applied.dispose();
    assert_eq!(target.opacity(), 0.6);
    source.on_next(0.9);
    assert_eq!(target.opacity(), 0.9, "Preview did not replace the binding");
    applied.dispose();
    assert_eq!(animation.fill_mode(), FillMode::Both);
    binding.dispose();
}

#[test]
fn animation_preview_midway_stop_restores_local_and_regular_apply_still_commits() {
    let animation = create_opacity_animation(
        SetterValue::Value(Rc::new(1.0_f64)),
        SetterValue::Value(Rc::new(0.0_f64)),
    );
    let target = Border::new();
    target.set_opacity(0.7);
    let clock = TestClock::new();
    let preview = animation.apply_for_preview(&target, Some(clock.as_clock()), None);
    clock.step(SignedDuration::ZERO);
    clock.step(seconds(0.5));
    assert_eq!(target.opacity(), 0.5);
    preview.dispose();
    assert_eq!(target.opacity(), 0.7);
    let clock = TestClock::new();
    let ordinary = animation.apply(
        &target,
        Some(clock.as_clock()),
        Observable::single_value(true),
        None,
        true,
    );
    clock.step(SignedDuration::ZERO);
    clock.step(seconds(1.0));
    ordinary.dispose();
    assert_eq!(
        target.opacity(),
        0.0,
        "Application fill semantics are unchanged"
    );
}

#[test]
fn animation_preview_generated_transform_is_removed_after_completion() {
    let animation = Animation::new();
    animation.set_duration(seconds(1.0));
    animation.set_fill_mode(FillMode::Forward);
    animation.children().add(KeyFrame::with_key_time(
        seconds(0.0),
        [Setter::new(crate::media::RotateTransform::angle_property(), 0.0) as _],
    ));
    animation.children().add(KeyFrame::with_key_time(
        seconds(1.0),
        [Setter::new(crate::media::RotateTransform::angle_property(), 90.0) as _],
    ));
    let target = Border::new();
    assert!(target.render_transform().is_none());
    let clock = TestClock::new();
    let preview = animation.apply_for_preview(&target, Some(clock.as_clock()), None);
    clock.step(SignedDuration::ZERO);
    clock.step(seconds(1.0));
    let group = target
        .render_transform()
        .unwrap()
        .as_object()
        .unwrap()
        .downcast_ref::<crate::media::TransformGroup>()
        .unwrap()
        .to_ref();
    let angle = group
        .children()
        .iter()
        .find_map(|child| child.cast::<crate::media::RotateTransform>())
        .unwrap();
    assert_eq!(angle.angle(), 90.0);
    preview.dispose();
    assert!(target.render_transform().is_none());
    assert_eq!(angle.angle(), 0.0);
}

#[test]
fn animation_preview_failed_setup_removes_created_transform() {
    let animation = Animation::new();
    animation.set_duration(seconds(1.0));
    animation.set_fill_mode(FillMode::Forward);
    animation.set_speed_ratio(-1.0);
    animation.children().add(KeyFrame::with_key_time(
        seconds(1.0),
        [Setter::new(crate::media::RotateTransform::angle_property(), 90.0) as _],
    ));
    let target = Border::new();
    let clock = TestClock::new();
    let rejected = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        animation.apply_for_preview(&target, Some(clock.as_clock()), None)
    }));
    assert!(rejected.is_err());
    assert!(
        target.render_transform().is_none(),
        "Failed setup must remove its preview transform"
    );
    assert!(!target.is_animating(Visual::render_transform_property()));
}

/// Not from upstream (#567): `try_apply_for_preview` returns the programs the framework rejects
/// as `Err`, with the message `apply_for_preview` panics with, and applies nothing for them.
#[test]
fn animation_preview_rejections_are_errors_with_the_message_of_the_panic() {
    let rotate = || {
        let animation = Animation::new();
        animation.set_duration(seconds(1.0));
        animation.children().add(KeyFrame::with_key_time(
            seconds(1.0),
            [Setter::new(crate::media::RotateTransform::angle_property(), 90.0) as _],
        ));
        animation
    };
    let negative_speed = rotate();
    negative_speed.set_speed_ratio(-1.0);
    let negative_delay = create_opacity_animation(
        SetterValue::Value(Rc::new(1.0_f64)),
        SetterValue::Value(Rc::new(0.0_f64)),
    );
    negative_delay.set_delay(seconds(-1.0));
    let no_property = Animation::new();
    no_property.set_duration(seconds(1.0));
    no_property.children().add(KeyFrame::with_key_time(seconds(1.0), [Setter::empty() as _]));

    let border = |css: bool| {
        let target = Border::new();
        if css {
            let operations = crate::media::transformation::TransformOperations::parse("rotate(10deg)").unwrap();
            target.set_render_transform(Some(operations as Rc<dyn crate::media::ITransform>));
        }
        target.upcast::<Animatable>()
    };
    let cases: [(&Ref<Animation>, Ref<Animatable>, &str); 5] = [
        (&negative_speed, border(false), "SpeedRatio value cannot be negative."),
        (&negative_delay, border(false), "Delay value cannot be negative."),
        (&no_property, border(false), "No Setter property assigned."),
        (&rotate(), border(true), "CSS TransformOperations"),
        (&rotate(), crate::media::RotateTransform::new().upcast::<Animatable>(), "to type 'Visual'"),
    ];
    for (animation, target, expected) in cases {
        let transform = target.downcast_ref::<Visual>().and_then(Visual::render_transform);
        let error = animation
            .try_apply_for_preview(&target, Some(TestClock::new().as_clock()), None)
            .err()
            .expect("the program is rejected");
        assert!(error.0.contains(expected), "{error}");
        let render_transform = target.downcast_ref::<Visual>().and_then(Visual::render_transform);
        assert_eq!(transform.is_some(), render_transform.is_some(), "{expected}: nothing is applied");
        let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            animation.apply_for_preview(&target, Some(TestClock::new().as_clock()), None)
        }))
        .err()
        .expect("apply_for_preview panics");
        let message = panic
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| panic.downcast_ref::<&str>().map(|text| text.to_string()));
        assert_eq!(Some(error.0), message);
    }

    let animation = create_opacity_animation(
        SetterValue::Value(Rc::new(1.0_f64)),
        SetterValue::Value(Rc::new(0.0_f64)),
    );
    let target = Border::new();
    let clock = TestClock::new();
    let preview = animation.try_apply_for_preview(&target, Some(clock.as_clock()), None).unwrap();
    clock.step(SignedDuration::ZERO);
    clock.step(seconds(1.0));
    assert_eq!(target.opacity(), 0.0);
    preview.dispose();
    assert_eq!(target.opacity(), 1.0);
}

#[test]
fn animation_preview_completed_fill_keeps_original_program_precedence() {
    let first = create_opacity_animation(
        SetterValue::Value(Rc::new(1.0_f64)),
        SetterValue::Value(Rc::new(0.0_f64)),
    );
    let later = create_opacity_animation(
        SetterValue::Value(Rc::new(1.0_f64)),
        SetterValue::Value(Rc::new(0.5_f64)),
    );
    later.set_duration(seconds(2.0));
    later.children().get(1).set_key_time(seconds(2.0));
    let target = Border::new();
    target.set_opacity(0.8);
    let first_clock = TestClock::new();
    let later_clock = TestClock::new();
    let first_run = first.apply_for_preview(&target, Some(first_clock.as_clock()), None);
    let later_run = later.apply_for_preview(&target, Some(later_clock.as_clock()), None);
    first_clock.step(SignedDuration::ZERO);
    later_clock.step(SignedDuration::ZERO);
    later_clock.step(seconds(1.0));
    assert_eq!(target.opacity(), 0.75);
    first_clock.step(seconds(1.0));
    assert_eq!(
        target.opacity(),
        0.75,
        "Completing an earlier program must not mask a later program"
    );
    later_clock.step(seconds(2.0));
    assert_eq!(target.opacity(), 0.5);
    later_run.dispose();
    assert_eq!(
        target.opacity(),
        0.0,
        "The earlier completed program remains underneath"
    );
    first_run.dispose();
    assert_eq!(target.opacity(), 0.8);
}

#[test]
fn animation_preview_shared_generated_transform_outlives_its_creator_run() {
    let rotate = Animation::new();
    rotate.set_duration(seconds(2.0));
    rotate.set_fill_mode(FillMode::Forward);
    rotate.children().add(KeyFrame::with_key_time(
        seconds(0.0),
        [Setter::new(crate::media::RotateTransform::angle_property(), 0.0) as _],
    ));
    rotate.children().add(KeyFrame::with_key_time(
        seconds(2.0),
        [Setter::new(crate::media::RotateTransform::angle_property(), 90.0) as _],
    ));
    let scale = Animation::new();
    scale.set_duration(seconds(2.0));
    scale.set_fill_mode(FillMode::Forward);
    scale.children().add(KeyFrame::with_key_time(
        seconds(0.0),
        [Setter::new(crate::media::ScaleTransform::scale_x_property(), 1.0) as _],
    ));
    scale.children().add(KeyFrame::with_key_time(
        seconds(2.0),
        [Setter::new(crate::media::ScaleTransform::scale_x_property(), 2.0) as _],
    ));
    let target = Border::new();
    let rotate_clock = TestClock::new();
    let scale_clock = TestClock::new();
    let rotate_run = rotate.apply_for_preview(&target, Some(rotate_clock.as_clock()), None);
    let scale_run = scale.apply_for_preview(&target, Some(scale_clock.as_clock()), None);
    rotate_clock.step(SignedDuration::ZERO);
    scale_clock.step(SignedDuration::ZERO);
    rotate_clock.step(seconds(1.0));
    scale_clock.step(seconds(1.0));
    rotate_run.dispose();
    let group = target
        .render_transform()
        .expect("The later run still owns the shared transform")
        .as_object()
        .unwrap()
        .downcast_ref::<crate::media::TransformGroup>()
        .unwrap()
        .to_ref();
    let transform = group
        .children()
        .iter()
        .find_map(|child| child.cast::<crate::media::ScaleTransform>())
        .unwrap();
    assert_eq!(transform.scale_x(), 1.5);
    scale_clock.step(seconds(2.0));
    assert_eq!(transform.scale_x(), 2.0);
    scale_run.dispose();
    assert!(target.render_transform().is_none());
}

#[test]
fn animation_preview_reentrant_transform_user_retains_published_lease() {
    let rotate = Animation::new();
    rotate.set_duration(seconds(2.0));
    rotate.children().add(KeyFrame::with_key_time(
        seconds(2.0),
        [Setter::new(crate::media::RotateTransform::angle_property(), 90.0) as _],
    ));
    let scale = Animation::new();
    scale.set_duration(seconds(2.0));
    scale.children().add(KeyFrame::with_key_time(
        seconds(2.0),
        [Setter::new(crate::media::ScaleTransform::scale_x_property(), 2.0) as _],
    ));
    let target = Border::new();
    let rotate_clock = TestClock::new();
    let scale_clock = TestClock::new();
    let second: Rc<RefCell<Option<Rc<dyn IDisposable>>>> = Rc::new(RefCell::new(None));
    let capture = second.clone();
    let other_clock = scale_clock.clone();
    let weak_target = target.downgrade();
    let entered = Cell::new(false);
    let handler = target.property_changed(move |event| {
        if event.property() == Visual::render_transform_property().as_property()
            && !entered.replace(true)
        {
            let target = weak_target.upgrade().unwrap();
            *capture.borrow_mut() =
                Some(scale.apply_for_preview(&target, Some(other_clock.as_clock()), None));
        }
    }).detach();
    let first = rotate.apply_for_preview(&target, Some(rotate_clock.as_clock()), None);
    assert!(second.borrow().is_some());
    first.dispose();
    assert!(
        target.render_transform().is_some(),
        "The callback's preview retains the generated transform"
    );
    scale_clock.step(SignedDuration::ZERO);
    scale_clock.step(seconds(1.0));
    let group = target
        .render_transform()
        .unwrap()
        .as_object()
        .unwrap()
        .downcast_ref::<crate::media::TransformGroup>()
        .unwrap()
        .to_ref();
    let transform = group
        .children()
        .iter()
        .find_map(|child| child.cast::<crate::media::ScaleTransform>())
        .unwrap();
    assert_eq!(transform.scale_x(), 1.5);
    second.borrow_mut().take().unwrap().dispose();
    assert!(target.render_transform().is_none());
    handler.dispose();
}

fn create_root(
    animation: &Ref<Animation>,
    selector: crate::styling::Selector,
) -> (Ref<TestRoot>, Ref<Border>) {
    let style = Style::with_selector(selector);
    style.add_animation(animation);
    let root = TestRoot::new();
    root.styles().add(style);
    let target = Border::new();
    root.set_child(&target);
    (root, target)
}

/// A root whose resources hold a control theme for borders with
/// `animation`, and a border in it.
fn create_themed_root(animation: &Ref<Animation>) -> (Ref<TestRoot>, Ref<Border>) {
    let theme = ControlTheme::for_type::<Border>();
    theme.add_animation(animation);
    let root = TestRoot::new();
    let theme: BoxedValue = Rc::new(theme);
    root.resources()
        .add(ResourceKey::Type(Border::TYPE), Some(theme));
    let target = Border::new();
    root.set_child(&target);
    (root, target)
}

#[test]
fn control_theme_applies_animation() {
    let clock = start();
    let animation = create_opacity_animation(
        SetterValue::Value(Rc::new(1.0_f64)),
        SetterValue::Value(Rc::new(0.0_f64)),
    );
    let (_root, target) = create_themed_root(&animation);

    clock.pulse(SignedDuration::ZERO);
    assert_eq!(target.opacity(), 1.0);

    clock.pulse(seconds(0.5));
    assert_eq!(target.opacity(), 0.5);

    clock.pulse(seconds(1.0));
    assert_eq!(target.opacity(), 0.0);
}

struct KeyFrameValues {
    from: f64,
    to: f64,
}

crate::ferro_model!(KeyFrameValues, |b| b
    .read_only::<Value<f64>>("From", |vm| vm.from)
    .read_only::<Value<f64>>("To", |vm| vm.to));

#[test]
fn control_theme_applies_animation_with_bound_key_frame_values() {
    let clock = start();
    let from_binding: Rc<dyn BindingBase> = ReflectionBinding::new("From");
    let to_binding: Rc<dyn BindingBase> = ReflectionBinding::new("To");
    let animation = create_opacity_animation(
        SetterValue::BindingBase(from_binding),
        SetterValue::BindingBase(to_binding),
    );

    let theme = ControlTheme::for_type::<Border>();
    theme.add_animation(&animation);
    let root = TestRoot::new();
    let theme: BoxedValue = Rc::new(theme);
    root.resources()
        .add(ResourceKey::Type(Border::TYPE), Some(theme));
    let target = Border::new();
    let values: BoxedValue = Model::new_model(KeyFrameValues { from: 1.0, to: 0.0 });
    target.set_data_context(Some(values));
    root.set_child(&target);

    clock.pulse(SignedDuration::ZERO);
    assert_eq!(target.opacity(), 1.0);

    clock.pulse(seconds(0.5));
    assert_eq!(target.opacity(), 0.5);

    clock.pulse(seconds(1.0));
    assert_eq!(target.opacity(), 0.0);
}

#[test]
fn style_applies_animation_with_observable_key_frame_values() {
    let clock = start();
    let from: Rc<dyn crate::reactive::IObservable<BoxedValue>> =
        Observable::single_value(Rc::new(1.0_f64) as BoxedValue);
    let to: Rc<dyn crate::reactive::IObservable<BoxedValue>> =
        Observable::single_value(Rc::new(0.0_f64) as BoxedValue);
    let animation = create_opacity_animation(SetterValue::Binding(from), SetterValue::Binding(to));
    let (_root, target) = create_root(&animation, Selectors::of_type::<Border>());

    clock.pulse(SignedDuration::ZERO);
    assert_eq!(target.opacity(), 1.0);

    clock.pulse(seconds(0.5));
    assert_eq!(target.opacity(), 0.5);

    clock.pulse(seconds(1.0));
    assert_eq!(target.opacity(), 0.0);
}

#[test]
fn style_applies_animation() {
    let clock = start();
    let animation = create_opacity_animation(
        SetterValue::Value(Rc::new(1.0_f64)),
        SetterValue::Value(Rc::new(0.0_f64)),
    );
    let (_root, target) = create_root(&animation, Selectors::of_type::<Border>());

    clock.pulse(SignedDuration::ZERO);
    assert_eq!(target.opacity(), 1.0);

    clock.pulse(seconds(0.5));
    assert_eq!(target.opacity(), 0.5);

    clock.pulse(seconds(1.0));
    assert_eq!(target.opacity(), 0.0);
}

#[test]
fn bound_key_frame_value_follows_its_source() {
    let clock = start();
    let to = LightweightSubject::<BoxedValue>::new();
    let animation = create_opacity_animation(
        SetterValue::Value(Rc::new(1.0_f64)),
        SetterValue::Binding(Rc::new(to.clone())),
    );
    animation.set_fill_mode(FillMode::None);
    let (_root, target) = create_root(&animation, Selectors::of_type::<Border>());

    use crate::reactive::IObserver;
    to.on_next(Rc::new(0.5_f64));
    clock.pulse(SignedDuration::ZERO);
    clock.pulse(seconds(0.5));
    assert_eq!(target.opacity(), 0.75);

    to.on_next(Rc::new(0.0_f64));
    clock.pulse(seconds(0.75));
    assert_eq!(target.opacity(), 0.25);
}

#[test]
fn animation_of_style_with_activator_runs_while_the_style_is_active() {
    let clock = start();
    let animation = create_opacity_animation(
        SetterValue::Value(Rc::new(1.0_f64)),
        SetterValue::Value(Rc::new(0.0_f64)),
    );
    animation.set_fill_mode(FillMode::None);
    let (_root, target) = create_root(&animation, Selectors::of_type::<Border>().class("foo"));

    clock.pulse(SignedDuration::ZERO);
    clock.pulse(seconds(0.5));
    assert_eq!(target.opacity(), 1.0);
    assert!(!target.is_animating(Visual::opacity_property()));

    target.classes().add("foo");
    clock.pulse(seconds(1.0));
    clock.pulse(seconds(1.5));
    assert_eq!(target.opacity(), 0.5);

    target.classes().remove("foo");
    assert_eq!(target.opacity(), 1.0);
    assert!(!target.is_animating(Visual::opacity_property()));

    clock.pulse(seconds(1.75));
    assert_eq!(target.opacity(), 1.0);
}

#[test]
fn animations_are_disposed_when_the_style_is_detached() {
    let clock = start();
    let animation = create_opacity_animation(
        SetterValue::Value(Rc::new(1.0_f64)),
        SetterValue::Value(Rc::new(0.0_f64)),
    );
    animation.set_iteration_count(crate::animation::IterationCount::INFINITE);
    animation.set_fill_mode(FillMode::None);
    let (root, target) = create_root(&animation, Selectors::of_type::<Border>());

    clock.pulse(SignedDuration::ZERO);
    clock.pulse(seconds(0.5));
    assert_eq!(target.opacity(), 0.5);

    root.styles().clear();

    assert_eq!(target.opacity(), 1.0);
    clock.pulse(seconds(0.75));
    assert_eq!(target.opacity(), 1.0);
    assert!(!clock.has_observers());
}

/// The style instances of `target` that have extras, of all its style instances.
fn instances_with_extras(target: &Border) -> (usize, usize) {
    let frames = target.values().frames();
    let instances: Vec<&crate::styling::StyleInstance> =
        frames.iter().filter_map(|frame| frame.as_any().downcast_ref()).collect();
    (instances.iter().filter(|instance| instance.has_extras()).count(), instances.len())
}

#[test]
fn only_a_style_instance_with_animations_keeps_extras() {
    // Section 9.64 of desktop-performance.md: what few instances have is not a part of every instance.
    // A frame is its entries, its owner and its priorities; an instance adds itself, its activator, its
    // extras, whether it is active and its source.
    let words = std::mem::size_of::<usize>();
    let weak = std::mem::size_of::<WeakRef<FerroObject>>();
    let frame = std::mem::size_of::<crate::property_store::ValueFrameBase>();
    assert!(frame <= 5 * words + weak, "{frame}");
    let instance = std::mem::size_of::<crate::styling::StyleInstance>();
    assert!(instance <= frame + 5 * words + weak, "{instance}");
    // The instances of the styles are those of the frames, without the shared states of the style engine.
    crate::styling::testing::use_new_engine(false);
    let clock = start();
    let animation = create_opacity_animation(
        SetterValue::Value(Rc::new(1.0_f64)),
        SetterValue::Value(Rc::new(0.0_f64)),
    );
    animation.set_fill_mode(FillMode::None);
    let animated = Style::with_selector(Selectors::of_type::<Border>().class("foo"));
    animated.add_animation(&animation);
    let setters = Style::with_selector(Selectors::of_type::<Border>().class("foo"));
    setters.add(Setter::new(Layoutable::width_property(), 12.0_f64));
    let root = TestRoot::new();
    root.styles().add(animated);
    root.styles().add(setters);
    let target = Border::new();
    root.set_child(&target);

    assert_eq!(instances_with_extras(&target), (1, 2));

    // The instance without extras is activated and deactivated as the one with them.
    clock.pulse(SignedDuration::ZERO);
    target.classes().add("foo");
    assert_eq!(target.width(), 12.0);
    clock.pulse(seconds(1.0));
    clock.pulse(seconds(1.5));
    assert_eq!(target.opacity(), 0.5);
    assert_eq!(instances_with_extras(&target), (1, 2));

    target.classes().remove("foo");
    assert!(target.width().is_nan());
    assert_eq!(target.opacity(), 1.0);

    root.styles().clear();
    assert_eq!(instances_with_extras(&target), (0, 0));
    clock.pulse(seconds(1.75));
    assert!(!clock.has_observers());
    crate::styling::testing::use_new_engine(true);
}

/// A style that animates the opacity to a value, from what it is when the animation starts, and keeps the last value.
fn opacity_style(selector: crate::styling::Selector, duration: f64, to: f64) -> Ref<Style> {
    let animation = Animation::new();
    animation.set_duration(seconds(duration));
    animation.set_fill_mode(FillMode::Forward);
    animation.children().add(KeyFrame::with_key_time(seconds(duration), [Setter::new(Visual::opacity_property(), to) as _]));
    let style = Style::with_selector(selector);
    style.add_animation(&animation);
    style
}

/// Two styles that one class turns on animate the same property. The animation of the stronger one starts first: it goes on from the value the element
/// had, not from the one that the short animation of the weaker style leaves.
#[test]
fn animations_that_one_class_starts_begin_with_the_strongest_style() {
    for shares in [false, true] {
        crate::styling::testing::use_new_engine(shares);
        for of_ancestor in [false, true] {
            let clock = start();
            let selector = || match of_ancestor {
                false => Selectors::of_type::<Border>().class("foo"),
                true => Selectors::of_type::<TestRoot>().class("foo").descendant().of_type::<Border>(),
            };
            let root = TestRoot::new();
            root.styles().add(opacity_style(selector(), 0.0000001, 0.25));
            root.styles().add(opacity_style(selector(), 1.0, 0.5));
            let target = Border::new();
            root.set_child(&target);
            clock.pulse(SignedDuration::ZERO);
            let classes = if of_ancestor { root.classes() } else { target.classes() };
            classes.add("foo");
            let seen = [1.0, 1.25, 1.5, 2.0].map(|time| {
                clock.pulse(seconds(time));
                target.opacity()
            });
            assert_eq!(seen, [1.0, 0.875, 0.75, 0.5], "shares {shares}, of an ancestor {of_ancestor}");
        }
    }
    crate::styling::testing::use_new_engine(true);
}

/// Styles that go while their animations run end the strongest first, by their class and with the styles: what is left is the value of the weaker one.
#[test]
fn animations_that_end_together_leave_what_the_weaker_style_gave() {
    let run = |shares: bool, by_class: bool| {
        crate::styling::testing::use_new_engine(shares);
        let clock = start();
        let selector = || Selectors::of_type::<Border>().class("foo");
        let root = TestRoot::new();
        root.styles().add(opacity_style(selector(), 1.0, 0.0));
        root.styles().add(opacity_style(selector(), 1.0, 0.5));
        let target = Border::new();
        root.set_child(&target);
        clock.pulse(SignedDuration::ZERO);
        target.classes().add("foo");
        clock.pulse(seconds(1.0));
        clock.pulse(seconds(1.5));
        let midway = target.opacity();
        if by_class {
            target.classes().remove("foo");
        } else {
            root.styles().clear();
        }
        (midway, target.opacity())
    };
    for by_class in [false, true] {
        let [frames, states] = [false, true].map(|shares| run(shares, by_class));
        assert_eq!(frames, states, "by the class {by_class}");
    }
    crate::styling::testing::use_new_engine(true);
}

/// With the shared states of the style engine, a style with animations is a rule like the others: the element has no
/// frame for it, and the animations run while the rule is on, as those of an instance do while it is active.
#[test]
fn a_style_with_animations_is_a_rule_of_the_shared_states() {
    let clock = start();
    let animation = create_opacity_animation(
        SetterValue::Value(Rc::new(1.0_f64)),
        SetterValue::Value(Rc::new(0.0_f64)),
    );
    animation.set_fill_mode(FillMode::None);
    let animated = Style::with_selector(Selectors::of_type::<Border>().class("foo"));
    animated.add_animation(&animation);
    let setters = Style::with_selector(Selectors::of_type::<Border>().class("foo"));
    setters.add(Setter::new(Layoutable::width_property(), 12.0_f64));
    let root = TestRoot::new();
    root.styles().add(animated);
    root.styles().add(setters);
    let target = Border::new();
    root.set_child(&target);
    assert_eq!(instances_with_extras(&target), (0, 0));

    clock.pulse(SignedDuration::ZERO);
    target.classes().add("foo");
    assert_eq!(target.width(), 12.0);
    clock.pulse(seconds(1.0));
    clock.pulse(seconds(1.5));
    assert_eq!(target.opacity(), 0.5);
    assert_eq!(instances_with_extras(&target), (0, 0));

    target.classes().remove("foo");
    assert!(target.width().is_nan());
    assert_eq!(target.opacity(), 1.0);

    root.styles().clear();
    clock.pulse(seconds(1.75));
    assert!(!clock.has_observers());
}

// --- The animation tests of the upstream style tests (`Styling/StyleTests.cs`) ---
//
// They are here because they need the clocks of the animation tests. `Class1`
// is the class of the styling tests.

use crate::animation::Cue;
use crate::media::Brushes;
use crate::styling::test_support::Class1;
use crate::styling::testing::try_attach;

fn green() -> Rc<dyn IBrush> {
    Brushes::green()
}

fn yellow() -> Rc<dyn IBrush> {
    Brushes::yellow()
}

fn blue() -> Rc<dyn IBrush> {
    Brushes::blue()
}

fn double_animation() -> Ref<Animation> {
    let animation = Animation::new();
    animation.set_duration(seconds(1.0));
    let first = KeyFrame::new();
    first
        .setters()
        .add(Setter::new(Class1::double_property(), 5.0) as _);
    animation.children().add(first);
    animation.children().add(KeyFrame::with_cue(
        Cue::new(1.0),
        [Setter::new(Class1::double_property(), 10.0) as _],
    ));
    animation
}

#[test]
fn animations_should_be_activated() {
    let style = Style::with_selector(Selectors::of_type::<Class1>());
    style.add_animation(&double_animation());

    let clock = TestClock::new();
    let target = Class1::new();
    target.set_clock(Some(clock.as_clock()));

    try_attach(&style, &target, None);

    assert_eq!(0.0, target.double());

    clock.step(SignedDuration::ZERO);
    assert_eq!(5.0, target.double());

    clock.step(seconds(0.5));
    assert_eq!(7.5, target.double());
}

#[test]
fn animations_with_trigger_should_be_activated_and_deactivated() {
    let style = Style::with_selector(Selectors::of_type::<Class1>().class("foo"));
    style.add_animation(&double_animation());

    let clock = TestClock::new();
    let target = Class1::new();
    target.set_clock(Some(clock.as_clock()));

    try_attach(&style, &target, None);

    assert_eq!(0.0, target.double());

    target.classes().add("foo");
    clock.step(SignedDuration::ZERO);
    assert_eq!(5.0, target.double());

    clock.step(seconds(0.5));
    assert_eq!(7.5, target.double());

    target.classes().remove("foo");
    assert_eq!(0.0, target.double());
}

#[test]
fn animations_with_activator_trigger_should_be_activated_and_deactivated() {
    let clock = TestClock::new();
    let border = Border::new();

    let root = TestRoot::new();
    root.set_clock(Some(clock.as_clock()));

    let animation = Animation::new();
    animation.set_duration(seconds(1.0));
    animation.children().add(KeyFrame::with_cue(
        Cue::new(0.0),
        [Setter::new(Border::background_property(), Some(green())) as _],
    ));
    animation.children().add(KeyFrame::with_cue(
        Cue::new(1.0),
        [Setter::new(Border::background_property(), Some(green())) as _],
    ));
    let style = Style::with_setters(
        Selectors::of_type::<Border>().not(Selectors::class(None, "foo")),
        [Setter::new(Border::background_property(), Some(yellow()))],
    );
    style.add_animation(&animation);
    root.styles().add(style);
    root.styles().add(Style::with_setters(
        Selectors::of_type::<Border>().class("foo"),
        [Setter::new(Border::background_property(), Some(blue()))],
    ));
    root.set_child(&border);

    root.measure(Size::INFINITY);

    assert!(border.background() == Some(yellow()));

    clock.step(seconds(0.5));
    assert!(border.background() == Some(green()));

    border.classes().add("foo");
    assert!(border.background() == Some(blue()));
}

/// An animator of `bool` values, given explicitly for a property of another type.
struct BoolValuesAnimator;

impl crate::animation::InterpolatingAnimator for BoolValuesAnimator {
    type Value = bool;

    fn interpolate(&self, progress: f64, old_value: &bool, new_value: &bool) -> bool {
        if progress < 0.5 { *old_value } else { *new_value }
    }
}

#[test]
fn an_animator_that_rejects_its_property_is_an_error_of_apply_without_a_panic() {
    let program = || {
        let animator: Rc<dyn crate::animation::ICustomAnimator> = Rc::new(BoolValuesAnimator);
        let setter: Rc<dyn crate::animation::IAnimationSetter> =
            Setter::new(crate::layout::Layoutable::width_property(), 20.0);
        Animation::set_animator(&setter, animator);
        let animation = Animation::new();
        animation.set_duration(seconds(1.0));
        animation.children().add(KeyFrame::with_key_time(seconds(1.0), [setter as _]));
        animation
    };
    let expected = "Unable to animate property";

    // The preview of the Designer and `try_apply` return the error of the animator.
    let animation = program();
    let target = Border::new();
    let error = animation
        .try_apply_for_preview(&target, Some(TestClock::new().as_clock()), None)
        .err()
        .expect("the animator rejects the property");
    assert!(error.0.contains(expected), "{error}");
    let error = animation
        .try_apply(&target, Some(TestClock::new().as_clock()), Observable::single_value(true), None, true)
        .err()
        .expect("the animator rejects the property");
    assert!(error.0.contains(expected), "{error}");

    // `apply` raises it on the dispatcher and applies nothing.
    let _scope = crate::threading::Dispatcher::unit_test_scope();
    let raised = Rc::new(RefCell::new(None::<String>));
    let seen = raised.clone();
    let _handler = crate::threading::Dispatcher::current_dispatcher().unhandled_exception(move |args| {
        *seen.borrow_mut() = args.exception_message().map(str::to_owned);
        args.set_handled(true);
    });
    let clock = TestClock::new();
    let applied = animation.apply(&target, Some(clock.as_clock()), Observable::single_value(true), None, true);
    clock.step(SignedDuration::ZERO);
    clock.step(seconds(1.0));
    assert!(raised.take().is_some_and(|message| message.contains(expected)));
    assert!(target.width().is_nan(), "nothing is applied");
    applied.dispose();
}

#[test]
fn style_animation_stops_on_visual_detach_and_restarts_on_reattach() {
    use crate::animation::IterationCount;
    use crate::media::{TransformGroup, TranslateTransform};

    let clock = start();

    // Infinite opacity animation and infinite TranslateTransform.X animation
    // driven by a style class (the same pattern as ProgressBar :indeterminate).
    let opacity_anim = Animation::new();
    opacity_anim.set_duration(seconds(1.0));
    opacity_anim.set_iteration_count(IterationCount::INFINITE);
    opacity_anim.children().add(KeyFrame::with_cue(
        Cue::new(0.0),
        [Setter::new(Visual::opacity_property(), 0.2_f64) as _],
    ));
    opacity_anim.children().add(KeyFrame::with_cue(
        Cue::new(1.0),
        [Setter::new(Visual::opacity_property(), 1.0_f64) as _],
    ));

    let translate_anim = Animation::new();
    translate_anim.set_duration(seconds(2.0));
    translate_anim.set_iteration_count(IterationCount::INFINITE);
    translate_anim.children().add(KeyFrame::with_cue(
        Cue::new(0.0),
        [Setter::new(TranslateTransform::x_property(), 0.0_f64) as _],
    ));
    translate_anim.children().add(KeyFrame::with_cue(
        Cue::new(1.0),
        [Setter::new(TranslateTransform::x_property(), 200.0_f64) as _],
    ));

    let style = Style::with_selector(Selectors::of_type::<Border>().class("pulse"));
    style.add_animation(&opacity_anim);
    style.add_animation(&translate_anim);

    let root = TestRoot::new();
    root.styles().add(style);
    let target = Border::new();
    root.set_child(&target);

    let read_x = |b: &Border| -> f64 {
        b.render_transform()
            .and_then(|tr| tr.as_object().map(|o| o.to_ref()))
            .and_then(|o| o.cast::<TransformGroup>())
            .and_then(|g| g.children().iter().find_map(|c| c.cast::<TranslateTransform>()))
            .expect("transform group with translate transform")
            .x()
    };

    target.classes().add("pulse");
    assert!(clock.has_observers());
    clock.pulse(seconds(0.0));
    assert!((target.opacity() - 0.2).abs() < 1e-6);
    assert!((read_x(&target) - 0.0).abs() < 1e-6);

    clock.pulse(seconds(0.5));
    assert!((target.opacity() - 0.6).abs() < 1e-6);
    assert!((read_x(&target) - 50.0).abs() < 1e-6);

    // Detach ONLY from visual tree (keeping logical tree + style match intact,
    // as TabControl / ContentControl / Popup do).
    root.visual_children().remove(&target.clone().upcast());
    // Tick once to allow ClockRows::is_ending to leave the clock cleanly.
    clock.pulse(seconds(1.0));
    assert!(!clock.has_observers(), "detached visual must not keep ticking the clock");

    // Re-attach to visual tree without touching classes or styles: both
    // animations must automatically restart and advance on ticks.
    root.visual_children().add(target.clone().upcast());
    assert!(clock.has_observers(), "re-attached visual must restart active style animations");
    clock.pulse(seconds(2.0));
    assert!((target.opacity() - 0.2).abs() < 1e-6);
    assert!((read_x(&target) - 0.0).abs() < 1e-6);
    clock.pulse(seconds(2.5));
    assert!((target.opacity() - 0.6).abs() < 1e-6);
    assert!((read_x(&target) - 50.0).abs() < 1e-6);

    // Second detach/re-attach cycle must also resume cleanly.
    root.visual_children().remove(&target.clone().upcast());
    clock.pulse(seconds(3.0));
    assert!(!clock.has_observers());
    root.visual_children().add(target.clone().upcast());
    assert!(clock.has_observers());
    clock.pulse(seconds(4.0));
    clock.pulse(seconds(4.5));
    assert!((read_x(&target) - 50.0).abs() < 1e-6);

    // Removing the matching class while detached prevents restart on re-attach.
    root.visual_children().remove(&target.clone().upcast());
    target.classes().remove("pulse");
    clock.pulse(seconds(5.0));
    assert!(!clock.has_observers());
    root.visual_children().add(target.clone().upcast());
    assert!(!clock.has_observers(), "unmatched style animation must not restart on re-attach");
}

#[test]
fn completed_finite_style_animation_does_not_replay_on_reattach() {
    let clock = start();
    let animation = create_opacity_animation(
        SetterValue::Value(Rc::new(0.2_f64)),
        SetterValue::Value(Rc::new(0.8_f64)),
    );
    animation.set_fill_mode(FillMode::Forward);
    let style = Style::with_selector(Selectors::of_type::<Border>().class("once"));
    style.add_animation(&animation);

    let root = TestRoot::new();
    root.styles().add(style);
    let target = Border::new();
    root.set_child(&target);

    target.classes().add("once");
    clock.pulse(seconds(0.0));
    clock.pulse(seconds(1.0));
    clock.pulse(seconds(2.0));
    assert!((target.opacity() - 0.8).abs() < 1e-6);
    assert!(!clock.has_observers());

    // Detach and re-attach after natural completion: must not replay.
    root.visual_children().remove(&target.clone().upcast());
    root.visual_children().add(target.clone().upcast());
    assert!(!clock.has_observers(), "already-completed finite animation must not replay on re-attach");
    assert!((target.opacity() - 0.8).abs() < 1e-6);
}
