use super::*;
use crate::animation::transitions::DoubleTransition;
use crate::animation::{
    Animatable, Animation, FillMode, IterationCount, KeyFrame, PlaybackDirection, Transitions,
};
use crate::data::BindingPriority;
use crate::media::Brushes;
use crate::controls::ResourceKey;
use crate::styling::test_support::try_attach;
use crate::styling::{ControlTheme, Selectors, Setter, Style};
use crate::threading::CancellationToken;

fn create_target() -> Rc<MockTransition> {
    MockTransition::new(Visual::opacity_property())
}

fn create_control(transition: &Rc<MockTransition>) -> (Ref<Border>, Ref<TestRoot>) {
    let control = Border::new();
    control.set_transitions(Some(Transitions::from_items([transition.handle()])));
    let root = TestRoot::with_child(&control);
    (control, root)
}

fn create_styled_control(
    transition1: Option<Rc<MockTransition>>,
    transition2: Option<Rc<MockTransition>>,
) -> (Ref<Border>, Ref<TestRoot>) {
    let transition1 = transition1.unwrap_or_else(create_target);
    let transition2 = transition2.unwrap_or_else(|| MockTransition::new(Layoutable::width_property()));

    let control = Border::new();
    control.styles().add(Style::with_setters(
        Selectors::of_type::<Border>(),
        [Setter::new(Animatable::transitions_property(), Some(Transitions::from_items([transition1.handle()])))],
    ));
    control.styles().add(Style::with_setters(
        Selectors::of_type::<Border>().class("foo"),
        [Setter::new(Animatable::transitions_property(), Some(Transitions::from_items([transition2.handle()])))],
    ));

    let root = TestRoot::with_child(&control);
    (control, root)
}

/// A root with a clock and a style that applies `animation` to borders,
/// and a border in it.
fn animated_border(animation: &Ref<Animation>) -> (Rc<TestClock>, Ref<TestRoot>, Ref<Border>) {
    let clock = TestClock::new();
    let root = TestRoot::new();
    root.set_clock(Some(clock.as_clock()));
    let style = Style::with_selector(Selectors::of_type::<Border>());
    style.add_animation(animation);
    root.styles().add(style);
    let target = Border::new();
    target.set_background(Some(Brushes::red()));
    root.set_child(&target);
    (clock, root, target)
}

fn opacity_animation(from: f64, to: f64, duration: f64) -> Ref<Animation> {
    let animation = Animation::new();
    animation.set_duration(seconds(duration));
    animation.children().add(KeyFrame::with_key_time(seconds(0.0), [Setter::new(Visual::opacity_property(), from) as _]));
    animation.children().add(KeyFrame::with_key_time(seconds(1.0), [Setter::new(Visual::opacity_property(), to) as _]));
    animation
}

#[test]
fn transition_is_not_applied_when_not_attached_to_visual_tree() {
    let target = create_target();
    let control = Border::new();
    control.set_transitions(Some(Transitions::from_items([target.handle()])));

    control.set_opacity(0.5);

    assert_eq!(target.call_count(), 0);
}

#[test]
fn transition_is_not_applied_to_initial_style() {
    start();
    let target = create_target();
    let control = Border::new();
    control.set_transitions(Some(Transitions::from_items([target.handle()])));

    let root = TestRoot::new();
    root.styles()
        .add(Style::with_setters(Selectors::of_type::<Border>(), [Setter::new(Visual::opacity_property(), 0.8)]));

    root.set_child(&control);

    assert_eq!(control.opacity(), 0.8);
    assert_eq!(target.call_count(), 0);
}

#[test]
fn transition_is_applied_when_local_value_changes() {
    start();
    let target = create_target();
    let (control, _root) = create_control(&target);

    control.set_opacity(0.5);

    assert!(target.was_applied(1.0, 0.5));
}

/// The change is told at once, and the transition hears it where the value is an effective one as it does in a slot.
#[test]
fn a_transition_hears_a_change_wherever_the_value_is() {
    start();
    let target = create_target();
    let (control, _root) = create_control(&target);
    let property = Visual::opacity_property();
    let before = crate::property_store::TOLD_WITH_WHAT_FOLLOWS.get();
    control.set_opacity(0.5);
    assert!(control.values().get_effective_value(property.as_property()).is_none());
    assert!(target.was_applied(1.0, 0.5));
    control.set_value_with_priority(property, 0.2, BindingPriority::Style);
    assert!(control.values().get_effective_value(property.as_property()).is_some());
    target.clear();
    control.set_opacity(0.7);
    assert_eq!(target.call_count(), 1);
    assert!(target.was_applied(0.5, 0.7));
    assert_eq!(crate::property_store::TOLD_WITH_WHAT_FOLLOWS.get(), before);
}

#[test]
fn transition_is_not_applied_when_animated_value_changes() {
    start();
    let target = create_target();
    let (control, _root) = create_control(&target);

    control.set_value_with_priority(Visual::opacity_property(), 0.5, BindingPriority::Animation);

    assert_eq!(target.call_count(), 0);
}

#[test]
fn invalid_values_in_animation_should_not_crash_animations() {
    start();
    // A missing value and a value of the wrong type.
    let invalid_values: [Option<BoxedValue>; 2] = [None, Some(Rc::new("stringValue".to_string()))];
    for invalid_value in invalid_values {
        let keyframe1 = KeyFrame::with_key_time(seconds(0.0), []);
        let setter = Setter::empty();
        setter.set_property(Some(Layoutable::width_property()));
        setter.set_value(Some(crate::styling::SetterValue::Value(Rc::new(1.0_f64))));
        keyframe1.setters().add(setter);

        let keyframe2 = KeyFrame::with_key_time(seconds(2.0), []);
        let setter = Setter::empty();
        setter.set_property(Some(Layoutable::width_property()));
        setter.set_value(invalid_value.map(crate::styling::SetterValue::Value));
        keyframe2.setters().add(setter);

        let animation = Animation::new();
        animation.set_duration(seconds(2.0));
        animation.children().add(keyframe1);
        animation.children().add(keyframe2);
        animation.set_iteration_count(IterationCount::INFINITE);
        animation.set_playback_direction(PlaybackDirection::Alternate);

        let (clock, _root, _target) = animated_border(&animation);

        clock.step(seconds(0.0));
        clock.step(seconds(1.0));
        clock.step(seconds(2.0));
        clock.step(seconds(3.0));
    }
}

#[test]
fn transition_is_not_applied_when_style_trigger_changes_with_local_value_present() {
    start();
    let target = create_target();
    let (control, _root) = create_control(&target);

    control.set_value(Visual::opacity_property(), 0.5);

    assert!(target.was_applied(1.0, 0.5));
    target.clear();

    control.set_value_with_priority(Visual::opacity_property(), 0.8, BindingPriority::StyleTrigger);

    assert_eq!(target.call_count(), 0);
}

#[test]
fn transition_is_disposed_when_local_value_changes() {
    start();
    let target = create_target();
    let (control, _root) = create_control(&target);

    control.set_opacity(0.5);
    target.disposed.set(0);
    control.set_opacity(0.4);

    assert_eq!(target.disposed.get(), 1);
}

#[test]
fn new_transition_is_applied_when_local_value_changes() {
    start();
    let target = create_target();
    let (control, _root) = create_control(&target);

    let first = Cell::new(true);
    *target.on_apply.borrow_mut() = Some(Rc::new(move |control: &Animatable| {
        if first.replace(false) {
            control.set_value_with_priority(Visual::opacity_property(), 0.9, BindingPriority::Animation);
        }
    }));

    control.set_opacity(0.5);

    assert_eq!(control.opacity(), 0.9);
    target.clear();

    control.set_opacity(0.4);

    assert!(target.was_applied(0.9, 0.4));
}

#[test]
fn transition_is_not_applied_when_removed_from_visual_tree() {
    start();
    let target = create_target();
    let (control, root) = create_control(&target);

    control.set_opacity(0.5);

    assert!(target.was_applied(1.0, 0.5));
    target.clear();

    root.remove_child(&control);
    control.set_opacity(0.8);

    assert_eq!(target.call_count(), 0);
}

#[test]
fn animation_is_cancelled_when_transition_removed() {
    start();
    let target = create_target();
    let (control, _root) = create_control(&target);

    control.set_opacity(0.5);
    control.transitions().unwrap().remove_at(0);

    assert_eq!(target.disposed.get(), 1);
}

#[test]
fn animation_is_cancelled_when_new_style_activates() {
    start();
    let target = create_target();
    let (control, _root) = create_styled_control(Some(target.clone()), None);

    control.set_opacity(0.5);

    assert_eq!(target.calls.borrow().as_slice(), &[ApplyCall { old_value: 1.0, new_value: 0.5 }]);

    control.classes().add("foo");

    assert_eq!(target.disposed.get(), 1);
}

#[test]
fn transition_from_style_trigger_is_applied() {
    start();
    let target = MockTransition::new(Layoutable::width_property());
    let (control, _root) = create_styled_control(None, Some(target.clone()));

    control.classes().add("foo");
    control.set_width(100.0);

    let calls = target.calls.borrow();
    assert_eq!(calls.len(), 1);
    assert!(calls[0].old_value.is_nan());
    assert_eq!(calls[0].new_value, 100.0);
}

fn opacity_transitions() -> Transitions {
    let transition = DoubleTransition::new();
    transition.set_property(Some(Visual::opacity_property()));
    transition.set_duration(seconds(1.0));
    Transitions::from_items([transition.into()])
}

#[test]
fn replacing_transitions_during_animation_does_not_throw_key_not_found() {
    start();
    let clock = TestClock::new();
    let root = TestRoot::new();
    root.set_clock(Some(clock.as_clock()));
    root.styles().add(Style::with_setters(
        Selectors::of_type::<Border>(),
        [Setter::new(Animatable::transitions_property(), Some(opacity_transitions()))],
    ));
    root.styles().add(Style::with_setters(
        Selectors::of_type::<Border>().class("foo"),
        [
            Setter::new(Animatable::transitions_property(), Some(opacity_transitions())),
            Setter::new(Visual::opacity_property(), 0.0),
        ],
    ));
    let target = Border::new();
    target.set_background(Some(Brushes::red()));
    root.set_child(&target);

    target.classes().add("foo");
    clock.step(seconds(0.0));
    clock.step(seconds(0.5));

    assert_eq!(target.opacity(), 0.5);

    target.classes().remove("foo");
}

#[test]
fn transitions_can_be_changed_to_collection_that_contains_the_same_transitions() {
    start();
    let target = create_target();
    let (control, _root) = create_control(&target);

    control.set_transitions(Some(Transitions::from_items([target.handle()])));
}

#[test]
fn run_normal_use_case_animation() {
    start();
    let animation = opacity_animation(1.0, 0.5, 10.0);
    let (clock, _root, target) = animated_border(&animation);

    clock.step(seconds(0.0));
    clock.step(seconds(0.99));

    assert!((0.5..=0.51).contains(&target.opacity()), "{}", target.opacity());
}

#[test]
fn run_normal_use_case_animation_with_infinite_iteration() {
    start();
    let animation = opacity_animation(0.0, 1.0, 1.0);
    animation.set_iteration_count(IterationCount::INFINITE);
    let (clock, _root, target) = animated_border(&animation);

    clock.step(seconds(0.0));

    for (time, expected) in [(0.5, 0.5), (1.0, 0.0), (1.5, 0.5), (2.0, 0.0)] {
        clock.step(seconds(time));
        assert_eq!(target.opacity(), expected, "at {time}");
    }
}

#[test]
fn changing_speed_ratio_keeps_playback_time_constant() {
    start();
    let animation = opacity_animation(0.0, 1.0, 1.0);
    let (clock, _root, target) = animated_border(&animation);

    clock.step(seconds(0.0));

    clock.step(seconds(0.25));
    animation.set_speed_ratio(2.0);
    assert_eq!(target.opacity(), 0.25);
    clock.step(seconds(0.25));
    assert_eq!(target.opacity(), 0.25);

    clock.step(seconds(0.25 + 0.125));
    assert_eq!(target.opacity(), 0.5);
    animation.set_speed_ratio(0.5);
    assert_eq!(target.opacity(), 0.5);
    clock.step(seconds(0.25 + 0.125));
    assert_eq!(target.opacity(), 0.5);

    clock.step(seconds(0.25 + 0.125 + 0.5));
    assert_eq!(target.opacity(), 0.75);
    animation.set_speed_ratio(1.0);
    assert_eq!(target.opacity(), 0.75);
    clock.step(seconds(0.25 + 0.125 + 0.5));
    assert_eq!(target.opacity(), 0.75);

    clock.step(seconds(0.25 + 0.125 + 0.5 + 0.25));
    assert_eq!(target.opacity(), 1.0);
}

#[test]
fn reversing_direction_past_initial_point_clamps_to_initial_point() {
    start();
    let animation = opacity_animation(0.0, 1.0, 1.0);
    animation.set_delay(seconds(0.5));
    animation.set_playback_direction(PlaybackDirection::Normal);
    let (clock, _root, target) = animated_border(&animation);

    for (time, expected) in [(0.0, 1.0), (0.5, 1.0), (1.0, 0.5)] {
        clock.step(seconds(time));
        assert_eq!(target.opacity(), expected, "at {time}");
    }

    animation.set_playback_direction(PlaybackDirection::Reverse);
    for (time, expected) in [(1.0, 0.5), (1.2, 0.3), (1.5, 0.0), (2.0, 0.0), (3.0, 0.0)] {
        clock.step(seconds(time));
        assert_eq!(target.opacity(), expected, "reversed at {time}");
    }

    animation.set_playback_direction(PlaybackDirection::Normal);
    for (time, expected) in [(3.0, 0.0), (3.5, 0.0), (4.0, 0.5), (4.5, 1.0)] {
        clock.step(seconds(time));
        assert_eq!(target.opacity(), expected, "resumed at {time}");
    }
}

#[test]
fn changing_speed_ratio_every_frame_should_not_lose_playback_time() {
    start();
    // One second of playback out of a ten second animation.
    let animation = {
        let animation = Animation::new();
        animation.set_duration(seconds(10.0));
        animation.children().add(KeyFrame::with_key_time(seconds(0.0), [Setter::new(Visual::opacity_property(), 0.0) as _]));
        animation.children().add(KeyFrame::with_key_time(seconds(10.0), [Setter::new(Visual::opacity_property(), 1.0) as _]));
        animation
    };
    let (clock, _root, target) = animated_border(&animation);

    clock.step(seconds(0.0));

    // 60 frames of 1/60th of a second. SpeedRatio stays effectively 1 but is
    // written on every frame, as it would be when bound to a slider being
    // dragged. Re-anchoring playback time on each change must not
    // accumulate rounding errors.
    let frame = SignedDuration::from_ticks(SignedDuration::TICKS_PER_SECOND / 60);
    let mut time = SignedDuration::ZERO;

    for i in 0..60 {
        time += frame;
        animation.set_speed_ratio(1.0 + i as f64 * 1e-9);
        clock.step(time);
    }

    assert_close(target.opacity(), 0.1, 0.001);
}

#[test]
fn reversing_infinite_animation_past_initial_point_replays_previous_iterations() {
    start();
    let animation = opacity_animation(0.0, 1.0, 1.0);
    animation.set_delay(seconds(0.5));
    animation.set_iteration_count(IterationCount::INFINITE);
    animation.set_fill_mode(FillMode::Both);
    let (clock, _root, target) = animated_border(&animation);

    clock.step(seconds(0.0));
    assert_eq!(target.opacity(), 0.0);

    // Initial delay, then half of the first iteration.
    clock.step(seconds(1.0));
    assert_eq!(target.opacity(), 0.5);

    animation.set_playback_direction(PlaybackDirection::Reverse);
    for (time, expected) in [
        (1.0, 0.5),
        (1.25, 0.25),
        // Back at the initial point.
        (1.5, 0.0),
        // The initial delay is mirrored around the initial point, so
        // crossing it while reversed takes twice the delay.
        (2.0, 0.0),
        (2.5, 0.0),
        // Past the delay, the iteration before the initial one plays
        // backwards.
        (2.75, 0.75),
        (3.0, 0.5),
        (3.5, 1.0),
    ] {
        clock.step(seconds(time));
        assert_eq!(target.opacity(), expected, "at {time}");
    }
}

#[test]
fn clock_is_inherited() {
    let clock = TestClock::new();
    let root = TestRoot::new();
    let child = Border::new();
    root.set_child(&child);
    assert!(child.clock().is_none());
    root.set_clock(Some(clock.as_clock()));
    assert!(child.clock() == Some(clock.as_clock()));
}

#[test]
fn transitions_collection_changes_are_tracked_while_attached() {
    start();
    let (control, _root) = {
        let control = Border::new();
        control.set_transitions(Some(Transitions::new()));
        let root = TestRoot::with_child(&control);
        (control, root)
    };
    let target = create_target();

    control.set_opacity(0.9);
    assert_eq!(target.call_count(), 0);

    control.transitions().unwrap().add(target.handle());
    control.set_opacity(0.5);
    assert!(target.was_applied(0.9, 0.5));

    control.transitions().unwrap().clear();
    assert_eq!(target.disposed.get(), 1);
    target.clear();
    control.set_opacity(0.2);
    assert_eq!(target.call_count(), 0);
}

#[test]
fn transitions_can_re_set_during_styling() {
    start();
    let target = create_target();
    let (control, _root) = create_control(&target);

    // Assigning and then clearing Transitions ensures we have a transition state
    // collection created.
    control.clear_value(Animatable::transitions_property());

    control.values().begin_styling();

    // Setting opacity then Transitions means that we receive the Transitions change
    // after the Opacity change when EndStyling is called.
    let style = Style::new();
    style.add_setter(Setter::new(Visual::opacity_property(), 0.5));
    style.add_setter(Setter::new(
        Animatable::transitions_property(),
        Some(Transitions::from_items([target.handle()])),
    ));

    try_attach(&style, &control, None);

    // Which means that the transition state hasn't been initialized with the new
    // Transitions when the Opacity change notification gets raised here.
    control.values().end_styling(&control);
}

#[test]
fn transitions_can_be_removed_while_transition_in_progress() {
    start();
    let transitions = opacity_transitions();
    let border_theme = ControlTheme::for_type::<Border>();
    border_theme.add_setter(Setter::new(Animatable::transitions_property(), Some(transitions.clone())));

    let clock = TestClock::new();
    let root = TestRoot::new();
    root.set_clock(Some(clock.as_clock()));
    let theme: BoxedValue = Rc::new(border_theme);
    root.resources().add(ResourceKey::Type(Border::TYPE), Some(theme));
    let border = Border::new();
    root.set_child(&border);

    assert_eq!(border.transitions(), Some(transitions));

    // First set property with a transition to a new value, and step the clock until
    // transition is complete.
    border.set_opacity(0.0);
    clock.step(seconds(0.0));
    clock.step(seconds(1.0));
    assert_eq!(border.opacity(), 0.0);

    // Now clear the property; a transition is now in progress but no local value is
    // set.
    border.clear_value(Visual::opacity_property());

    // Remove the transition by removing the control from the logical tree. This was
    // causing an exception.
    root.remove_child(&border);
}

#[test]
fn zero_duration_should_finish_animation() {
    start();
    let animation = Animation::new();
    animation.set_duration(seconds(2.0));
    animation.set_fill_mode(FillMode::Both);
    animation.children().add(KeyFrame::with_key_time(seconds(0.0), [Setter::new(Visual::opacity_property(), 1.0) as _]));
    animation.children().add(KeyFrame::with_key_time(seconds(2.0), [Setter::new(Visual::opacity_property(), 0.5) as _]));
    let (clock, _root, target) = animated_border(&animation);

    clock.step(seconds(0.0));
    clock.step(seconds(1.0));

    assert!(target.is_animating(Visual::opacity_property()));
    assert_eq!(target.opacity(), 0.75);

    // This is not the normal way to access and set the animations
    // object's Duration property to zero that is defined in styles
    // but this is still valid for the RunAsync version.
    animation.set_duration(SignedDuration::ZERO);

    clock.step(seconds(1.2));

    assert_eq!(target.opacity(), 0.5);
    assert!(!target.is_animating(Visual::opacity_property()));
}

#[test]
fn zero_duration_should_finish_animation_with_infinite_iteration() {
    start();
    let animation = opacity_animation(0.0, 1.0, 1.0);
    animation.set_iteration_count(IterationCount::INFINITE);
    let (clock, _root, target) = animated_border(&animation);

    clock.step(seconds(0.0));
    assert!(target.is_animating(Visual::opacity_property()));

    for (time, expected) in [(0.5, 0.5), (1.0, 0.0), (1.5, 0.5), (2.0, 0.0)] {
        clock.step(seconds(time));
        assert_eq!(target.opacity(), expected, "at {time}");
    }

    animation.set_duration(SignedDuration::ZERO);

    clock.step(seconds(1.2));

    assert_eq!(target.opacity(), 1.0);
    assert!(!target.is_animating(Visual::opacity_property()));
}

#[test]
fn changing_playback_direction_keeps_playback_time_constant() {
    start();
    let animation = opacity_animation(0.0, 1.0, 1.0);
    animation.set_playback_direction(PlaybackDirection::Normal);
    let (clock, _root, target) = animated_border(&animation);

    clock.step(seconds(0.0));

    clock.step(seconds(0.25));
    assert_eq!(target.opacity(), 0.25);

    clock.step(seconds(0.3));
    assert_eq!(target.opacity(), 0.3);
    animation.set_playback_direction(PlaybackDirection::Reverse);
    clock.step(seconds(0.3));
    assert_eq!(target.opacity(), 0.3);

    clock.step(seconds(0.35));
    assert_eq!(target.opacity(), 0.25);
}

#[test]
fn delay_between_iterations_behind_initial_point_is_in_front_of_iterations() {
    start();
    let animation = opacity_animation(0.0, 1.0, 1.0);
    animation.set_delay_between_iterations(seconds(0.5));
    animation.set_iteration_count(IterationCount::INFINITE);
    animation.set_playback_direction(PlaybackDirection::Normal);
    let (clock, _root, target) = animated_border(&animation);

    clock.step(seconds(0.0));
    assert_eq!(target.opacity(), 0.0);

    clock.step(seconds(0.1));
    assert_eq!(target.opacity(), 0.1);
    animation.set_playback_direction(PlaybackDirection::Reverse);
    clock.step(seconds(0.1));
    assert_eq!(target.opacity(), 0.1);

    clock.step(seconds(0.2));
    assert_eq!(target.opacity(), 0.0);

    clock.step(seconds(0.2 + 0.1));
    assert_eq!(target.opacity(), 0.9);

    clock.step(seconds(0.2 + 0.9));
    assert_close(target.opacity(), 0.1, 0.000001);

    clock.step(seconds(0.2 + 1.0));
    assert_eq!(target.opacity(), 0.0);

    clock.step(seconds(0.2 + 1.0 + 0.25));
    assert_eq!(target.opacity(), 0.0);

    clock.step(seconds(0.2 + 1.0 + 0.499));
    assert_eq!(target.opacity(), 0.0);

    clock.step(seconds(0.2 + 1.0 + 0.5));
    assert_eq!(target.opacity(), 1.0);

    clock.step(seconds(0.2 + 1.0 + 0.5 + 0.1));
    assert_eq!(target.opacity(), 0.9);
}

#[test]
fn zero_duration_with_delay_between_iterations_should_finish_animation() {
    start();
    let animation = Animation::new();
    animation.set_duration(SignedDuration::ZERO);
    animation.set_delay_between_iterations(seconds(0.5));
    animation.set_iteration_count(IterationCount::INFINITE);
    animation
        .children()
        .add(KeyFrame::with_cue(crate::animation::Cue::new(0.0), [Setter::new(Visual::opacity_property(), 0.0) as _]));
    animation
        .children()
        .add(KeyFrame::with_cue(crate::animation::Cue::new(1.0), [Setter::new(Visual::opacity_property(), 1.0) as _]));
    let (clock, _root, target) = animated_border(&animation);

    clock.step(seconds(0.0));

    assert!(!target.opacity().is_nan());
    assert_eq!(target.opacity(), 1.0);
    assert!(!target.is_animating(Visual::opacity_property()));

    clock.step(seconds(0.5));

    assert!(!target.opacity().is_nan());
}

#[test]
fn setting_duration_to_zero_with_delay_between_iterations_should_finish_animation() {
    start();
    let animation = opacity_animation(0.0, 1.0, 1.0);
    animation.set_delay_between_iterations(seconds(0.5));
    animation.set_iteration_count(IterationCount::INFINITE);
    let (clock, _root, target) = animated_border(&animation);

    clock.step(seconds(0.0));
    clock.step(seconds(0.5));
    assert_eq!(target.opacity(), 0.5);

    animation.set_duration(SignedDuration::ZERO);
    clock.step(seconds(1.0));

    assert!(!target.opacity().is_nan());
    assert_eq!(target.opacity(), 1.0);
    assert!(!target.is_animating(Visual::opacity_property()));
}

#[test]
fn reversing_direction_past_initial_point_parks_animation_until_resumed() {
    let animation = opacity_animation(0.0, 1.0, 1.0);

    let target = Border::new();
    target.set_background(Some(Brushes::red()));
    let clock = TestClock::new();
    let animation_run = animation.run_async_with_clock(&target, Some(clock.as_clock()), CancellationToken::none());

    clock.step(seconds(0.0));
    clock.step(seconds(0.5));
    assert_eq!(target.opacity(), 0.5);

    // Reverse the animation so that it runs back to its initial point, where a limited
    // number of iterations clamps it. The animation is parked rather than finished: it
    // stays subscribed, and so the run stays pending, because playback can still be
    // resumed by changing the direction back.
    animation.set_playback_direction(PlaybackDirection::Reverse);
    clock.step(seconds(0.5));
    clock.step(seconds(1.0));
    clock.step(seconds(10.0));
    assert_eq!(target.opacity(), 0.0);
    assert!(!animation_run.is_completed());

    // Resuming from the parked state runs the animation to its end and completes it.
    animation.set_playback_direction(PlaybackDirection::Normal);
    clock.step(seconds(10.0));
    clock.step(seconds(10.5));
    assert_eq!(target.opacity(), 0.5);

    clock.step(seconds(11.0));
    assert_eq!(target.opacity(), 1.0);
    assert!(animation_run.is_completed());
}

#[test]
fn try_get_transition_instance_returns_the_running_instance() {
    start();
    let clock = TestClock::new();
    let transition = DoubleTransition::new();
    transition.set_property(Some(Visual::opacity_property()));
    transition.set_duration(seconds(1.0));
    let handle: Rc<dyn crate::animation::ITransition> = (&transition).into();
    let border = Border::new();
    border.set_transitions(Some(Transitions::from_items([handle.clone()])));
    let root = TestRoot::with_child(&border);
    root.set_clock(Some(clock.as_clock()));

    assert!(border.try_get_transition_instance(&handle).is_none());

    border.set_opacity(0.0);
    let first = border.try_get_transition_instance(&handle).expect("a running transition");

    border.set_opacity(0.5);
    let second = border.try_get_transition_instance(&handle).expect("a running transition");
    assert!(!Rc::ptr_eq(&first, &second));

    let other: Rc<dyn crate::animation::ITransition> = DoubleTransition::new().into();
    assert!(border.try_get_transition_instance(&other).is_none());

    border.transitions().unwrap().clear();
    assert!(border.try_get_transition_instance(&handle).is_none());
}

/// A transition definition can be shared; its interruption state belongs to each target.
struct StatefulTransition {
    property: &'static crate::FerroProperty,
    received: RefCell<Vec<Option<usize>>>,
    fail: Cell<bool>,
    nested_property: Cell<Option<&'static crate::FerroProperty>>,
}

impl crate::animation::ITransition for StatefulTransition {
    fn apply(&self, control: &Animatable, _clock: Rc<dyn crate::animation::IClock>, _old: &BoxedValue, _new: &BoxedValue) -> Rc<dyn IDisposable> {
        let previous = control.take_transition_interruption_state::<Cell<usize>>().map(|state| state.get());
        self.received.borrow_mut().push(previous);
        control.report_transition_interruption_state(Rc::new(Cell::new(previous.unwrap_or(0) + 1)));
        if let Some(property) = self.nested_property.take() {
            control.set_value_untyped(property, &25.0_f64, BindingPriority::LocalValue);
        }
        assert!(!self.fail.get(), "test transition failure");
        Disposable::empty()
    }
    fn property(&self) -> &'static crate::FerroProperty { self.property }
    fn set_property(&self, _: &'static crate::FerroProperty) { unreachable!() }
}

impl StatefulTransition {
    fn new(property: &'static crate::FerroProperty) -> Rc<Self> {
        Rc::new(Self { property, received: RefCell::new(Vec::new()), fail: Cell::new(false), nested_property: Cell::new(None) })
    }
}

#[test]
fn transition_interruption_state_is_per_target_and_is_discarded_on_detach() {
    start();
    let transition = StatefulTransition::new(Visual::opacity_property());
    let a = Border::new();
    let b = Border::new();
    let root = TestRoot::with_child(&a);
    root.set_child(&b);
    a.set_transitions(Some(Transitions::from_items([transition.clone() as Rc<dyn crate::animation::ITransition>])));
    b.set_transitions(Some(Transitions::from_items([transition.clone() as Rc<dyn crate::animation::ITransition>])));
    a.set_opacity(0.25);
    b.set_opacity(0.5);
    a.set_opacity(0.75);
    root.remove_child(&a);
    root.set_child(&a);
    a.set_opacity(0.5);
    assert_eq!(*transition.received.borrow(), vec![None, None, Some(1), None]);
    assert!(a.take_transition_interruption_state::<Cell<usize>>().is_none());
    a.report_transition_interruption_state(Rc::new(Cell::new(100_usize)));
    assert!(a.take_transition_interruption_state::<Cell<usize>>().is_none());
}

#[test]
fn nested_transition_applications_restore_each_context() {
    start();
    let outer = StatefulTransition::new(Visual::opacity_property());
    let inner = StatefulTransition::new(Layoutable::width_property());
    let target = Border::new();
    target.set_width(10.0);
    target.set_transitions(Some(Transitions::from_items([
        outer.clone() as Rc<dyn crate::animation::ITransition>,
        inner.clone() as Rc<dyn crate::animation::ITransition>,
    ])));
    let _root = TestRoot::with_child(&target);
    outer.nested_property.set(Some(Layoutable::width_property()));
    target.set_opacity(0.5);
    target.set_opacity(0.25);
    target.set_width(50.0);
    assert_eq!(*outer.received.borrow(), vec![None, Some(1)]);
    assert_eq!(*inner.received.borrow(), vec![None, Some(1)]);
}

#[test]
fn panicking_transition_does_not_leave_an_application_context() {
    start();
    let transition = StatefulTransition::new(Visual::opacity_property());
    let target = Border::new();
    target.set_transitions(Some(Transitions::from_items([transition.clone() as Rc<dyn crate::animation::ITransition>])));
    let _root = TestRoot::with_child(&target);
    transition.fail.set(true);
    assert_panics(|| target.set_opacity(0.5));
    assert!(target.take_transition_interruption_state::<Cell<usize>>().is_none());
    transition.fail.set(false);
    target.set_opacity(0.25);
    assert_eq!(*transition.received.borrow(), vec![None, None]);
}

fn width_transitions() -> Transitions {
    let transition = DoubleTransition::new();
    transition.set_property(Some(Layoutable::width_property()));
    transition.set_duration(seconds(1.0));
    Transitions::from_items([transition.into()])
}

/// Not a port. A value that is not a number equals itself to the value
/// store and to the transitions (the reference compares with
/// `EqualityComparer<T>.Default` and `object.Equals`). With `==` a width
/// that is not set was a new base value every time it was set or read
/// again: here the second assignment of it started a transition of its own,
/// and the width of the end is not the one assigned last. In the split view
/// of the Fluent theme, whose pane has a transition of `Width` and a width
/// from a binding that has no source for a moment, the value the disposed
/// transition left was reported, taken for another change of the base value
/// and answered with a transition whose first value was reported the same
/// way, until the stack overflowed (the interaction tour of the catalog,
/// the SplitView page).
#[test]
fn a_transition_to_a_value_that_is_not_a_number_ends() {
    start();
    let clock = TestClock::new();
    let control = Border::new();
    control.set_transitions(Some(width_transitions()));
    let root = TestRoot::with_child(&control);
    root.set_clock(Some(clock.as_clock()));

    control.set_width(100.0);
    clock.step(seconds(0.0));
    clock.step(seconds(2.0));
    assert_eq!(100.0, control.width());

    control.set_width(50.0);
    clock.step(seconds(2.0));
    clock.step(seconds(2.5));
    assert_eq!(75.0, control.width());

    control.set_width(f64::NAN);
    clock.step(seconds(2.5));
    clock.step(seconds(5.0));
    assert!(control.width().is_nan());

    control.set_width(f64::NAN);
    control.set_width(10.0);
    clock.step(seconds(5.0));
    clock.step(seconds(8.0));
    assert_eq!(10.0, control.width());
}

/// Not a port: the equality of [`value_equals`](crate::ferro_property::value_equals).
#[test]
fn a_value_that_is_not_a_number_equals_itself_as_a_property_value() {
    use crate::ferro_property::value_equals;
    assert!(value_equals(&f64::NAN, &f64::NAN));
    assert!(value_equals(&f32::NAN, &f32::NAN));
    assert!(value_equals(&Some(f64::NAN), &Some(f64::NAN)));
    assert!(!value_equals(&Some(f64::NAN), &None));
    assert!(!value_equals(&1.0, &f64::NAN));
    assert!(value_equals(&1.5, &1.5));
    let (a, b): (BoxedValue, BoxedValue) = (Rc::new(f64::NAN), Rc::new(f64::NAN));
    assert!(*a == *b);
}

/// What a transition knows of its object is made when the property changes for the first time. Which transitions start, and from which value to which,
/// is the same after any history as where all of it is made with the transition.
#[test]
fn a_transition_starts_from_the_value_it_would_have_kept() {
    use crate::animation::animatable::KEEPS_AT_ONCE;
    type Seen = Vec<(u64, u64, Vec<Vec<(u64, u64)>>)>;
    start();
    let run = |seed: u64, keeps_at_once: bool| -> Seen {
        KEEPS_AT_ONCE.set(keeps_at_once);
        let (opacity, width) = (Visual::opacity_property(), Layoutable::width_property());
        let mut chance = seed;
        let mut next = move |count: usize| {
            chance = chance.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
            (chance >> 40) as usize % count
        };
        let known = [MockTransition::new(opacity.as_property()), MockTransition::new(width.as_property()), MockTransition::new(opacity.as_property())];
        let root = TestRoot::new();
        for (class, value) in [("a", 0.9), ("b", 0.8), ("c", 0.7)] {
            root.styles().add(Style::with_setters(Selectors::of_type::<Border>().class(class), [Setter::new(opacity, value), Setter::new(width, 100.0 * value)]));
        }
        let target = Border::new();
        root.set_child(&target);
        let mut animations = Vec::new();
        let mut seen = Seen::new();
        for _ in 0..100 {
            let value = [0.1, 0.3, 0.5, 0.8, 1.0][next(5)];
            match next(16) {
                0 | 1 => target.set_opacity(value),
                2 => target.clear_value(opacity),
                3 => target.set_current_value(opacity, value),
                4 => animations.push(target.set_value_with_priority(opacity, value, BindingPriority::Animation)),
                5 | 6 => {
                    if let Some(Some(animation)) = animations.pop() {
                        animation.dispose();
                    }
                }
                7 => target.set_width(100.0 * value),
                8..=10 => {
                    let class = ["a", "b", "c"][next(3)];
                    if !target.classes().remove(class) {
                        target.classes().add(class);
                    }
                }
                11 => target.disable_transitions(),
                12 => target.enable_transitions(),
                13 => target.set_transitions((next(4) != 0).then(|| Transitions::from_items(known.iter().filter(|_| next(2) == 0).map(MockTransition::handle)))),
                _ => {
                    let Some(list) = target.transitions() else { continue };
                    let one = known[next(3)].handle();
                    if !list.remove(&one) {
                        list.insert(next(list.count() + 1), one);
                    }
                }
            }
            let calls = known.iter().map(|one| one.calls.borrow().iter().map(|call| (call.old_value.to_bits(), call.new_value.to_bits())).collect()).collect();
            seen.push((target.opacity().to_bits(), target.width().to_bits(), calls));
        }
        KEEPS_AT_ONCE.set(false);
        seen
    };
    let mut started = 0;
    for seed in 1..400 {
        let (at_once, later) = (run(seed, true), run(seed, false));
        started += later.last().unwrap().2.iter().map(Vec::len).sum::<usize>();
        let differs = at_once.iter().zip(&later).position(|(one, other)| one != other);
        assert_eq!(differs, None, "of seed {seed}: {:?}", differs.map(|at| (&at_once[at], &later[at])));
    }
    assert!(started > 1000, "{started} transitions were started");
}
