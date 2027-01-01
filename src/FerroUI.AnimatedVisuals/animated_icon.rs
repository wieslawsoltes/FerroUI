//! WinUI's `AnimatedIcon` and `AnimatedIconSource` (`controls/dev/AnimatedIcon/AnimatedIcon.cpp`,
//! `AnimatedIcon.h` and `AnimatedIcon.idl` of microsoft-ui-xaml, commit
//! `7e4b0c2096be402f51cc8f7d203ebf67cff183d0`; MIT, Copyright (c) Microsoft Corporation, see
//! NOTICE.md).

use crate::animated_visual::{IAnimatedVisual, PROGRESS_PROPERTY};
use crate::codegen::{linear_easing, properties};
use crate::source::IAnimatedVisualSource;
use ferroui_base::data::BindingPriority;
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{LayoutableImpl, LayoutableImplExt};
use ferroui_base::media::Color;
use ferroui_base::reactive::Subscription;
use ferroui_base::rendering::composition::{
    CompositionBatchTypes, CompositionPropertySet, CompositionScopedBatch, ElementComposition,
    ICompositionObjectAnimations,
};
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_impl_classes, ferro_properties, ferro_property,
    instantiate, AttachedProperty, FerroObject, FerroObjectImpl, FerroObjectImplExt,
    FerroProperty, FerroPropertyChangedEventArgs, Rect, Ref, Size, StyledElementImpl,
    StyledProperty, StyledPropertyOptions, Vector, Vector3D, VisualImpl, VisualImplExt,
    VisualTreeAttachmentEventArgs, WeakRef,
};
use ferroui_controls::primitives::{TemplatedControl, TemplatedControlImpl, ToggleButton};
use ferroui_controls::{
    Button, Control, ControlImpl, IconElement, IconSource, IconSourceImpl, IconSourceImplExt,
    ListBoxItem, NavigationViewItemBase,
};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Duration;

const TRANSITION_INFIX: &str = "To";
const TRANSITION_START_SUFFIX: &str = "_Start";
const TRANSITION_END_SUFFIX: &str = "_End";

/// How an `AnimatedIcon` treats a state that changes while a transition plays (WinUI's internal
/// `AnimatedIconAnimationQueueBehavior`, set by its test hooks).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AnimatedIconAnimationQueueBehavior {
    /// The new transition cuts the one that plays.
    Cut,
    /// The new transition plays after the one that plays (the default).
    #[default]
    QueueOne,
    /// The one that plays is sped up, then the new one plays.
    SpeedUpQueueOne,
}

/// An icon that plays an animated visual between the states of the control that holds it (WinUI's
/// `AnimatedIcon`).
///
/// The visual is the composition tree of its [`source`](Self::source), built once and animated by
/// the compositor: a state change plays the segment between the markers of the transition
/// (`PointerOverToPressed_Start` to `PointerOverToPressed_End`), or cuts to the marker of the
/// state, as WinUI's `AnimatedIcon` looks them up. The state is the `AnimatedIcon.State` attached
/// property, which an icon inherits from its ancestors. Without a source that has a visual, the
/// icon shows the element of its [`fallback_icon_source`](Self::fallback_icon_source).
///
/// Deviation (FerroUI): WinUI's control templates set `AnimatedIcon.State` in their visual
/// states. FerroUI's themes style pseudo-classes, so an icon that has no state of its own or from
/// an ancestor follows the control that holds it (the nearest button, toggle button, check box,
/// list item or navigation item): `Normal`, `PointerOver` and `Pressed`, with `On`, `Off` or
/// `Indeterminate` after them for a toggle button, from the pseudo-classes `:pointerover`,
/// `:pressed`, `:checked` and `:indeterminate`. Mirroring follows FerroUI's flow direction rules:
/// the icon is not mirrored in a right-to-left flow unless `MirroredWhenRightToLeft` is set.
#[repr(C)]
pub struct AnimatedIcon {
    base: IconElement,
    visual: RefCell<Option<Box<dyn IAnimatedVisual>>>,
    progress_set: RefCell<Option<Rc<CompositionPropertySet>>>,
    /// The progress shown when the icon has no compositor (out of a visual tree, in tests).
    progress: Cell<f32>,
    fallback: RefCell<Option<Ref<IconElement>>>,
    current_state: RefCell<String>,
    previous_state: RefCell<String>,
    pending_state: RefCell<Option<String>>,
    queued_states: RefCell<VecDeque<String>>,
    queue_behavior: Cell<AnimatedIconAnimationQueueBehavior>,
    queue_length: Cell<usize>,
    is_playing: Cell<bool>,
    is_speed_up: Cell<bool>,
    previous_segment_length: Cell<f32>,
    duration_multiplier: Cell<f32>,
    speed_up_multiplier: Cell<f32>,
    batch: RefCell<Option<(Rc<CompositionScopedBatch>, Subscription)>>,
    host: RefCell<Option<(WeakRef<Control>, u64)>>,
    last_segment: RefCell<(String, String, String)>,
    attached: Cell<bool>,
}

ferro_class!(AnimatedIcon: IconElement);
ferro_class_info!(AnimatedIcon {
    new: AnimatedIcon::new,
    markup: {
        namespace: "FerroUI.Controls",
        content: Source,
    },
});
ferro_impl_classes!(AnimatedIcon: StyledElementImpl, InteractiveImpl, InputElementImpl, ControlImpl, TemplatedControlImpl);

ferro_properties! { impl AnimatedIcon {
    ferro_property!(
        /// Defines the `Source` property: the animated visual the icon plays.
        pub fn source_property() -> StyledProperty<Option<Rc<dyn IAnimatedVisualSource>>> {
            FerroProperty::register::<AnimatedIcon, _>("Source", None)
        }
    );
    ferro_property!(
        /// Defines the `FallbackIconSource` property: the icon shown when the source has no
        /// visual.
        pub fn fallback_icon_source_property() -> StyledProperty<Option<Ref<IconSource>>> {
            FerroProperty::register::<AnimatedIcon, _>("FallbackIconSource", None)
        }
    );
    ferro_property!(
        /// Defines the `MirroredWhenRightToLeft` property: whether the icon is mirrored in a
        /// right-to-left flow.
        pub fn mirrored_when_right_to_left_property() -> StyledProperty<bool> {
            FerroProperty::register::<AnimatedIcon, _>("MirroredWhenRightToLeft", false)
        }
    );
    ferro_property!(
        /// Defines the `State` attached property: the state an icon plays to (`Normal`,
        /// `PointerOver`, ...), inherited by the icons inside an element.
        pub fn state_property() -> AttachedProperty<String> {
            FerroProperty::register_attached_with::<AnimatedIcon, Control, _>(
                "State",
                StyledPropertyOptions::new(String::new()).inherits(true),
            )
        }
    );
} }

#[ferroui_base::ferro_override]
impl FerroObjectImpl for AnimatedIcon {
    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);
        let property = change.property();
        if property == Self::source_property().as_property() {
            this.on_source_property_changed();
        } else if property == Self::fallback_icon_source_property().as_property() {
            if this.visual.borrow().is_none() {
                this.set_fallback_icon();
            }
        } else if property == Self::mirrored_when_right_to_left_property().as_property() {
            this.invalidate_mirror_transform();
        } else if property == Self::state_property().as_property() {
            this.on_state_property_changed();
        } else if property == TemplatedControl::foreground_property().as_property() {
            this.try_set_foreground_property(None);
        }
    }
}

#[ferroui_base::ferro_override]
impl VisualImpl for AnimatedIcon {
    fn bypass_flow_direction_policies(this: &Self) -> bool {
        !this.mirrored_when_right_to_left()
    }

    fn on_attached_to_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_attached_to_visual_tree(this, e);
        this.attached.set(true);
        *this.current_state.borrow_mut() = this.get_state_value();
        this.construct_visual();
        this.watch_host();
    }

    fn on_detached_from_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_detached_from_visual_tree(this, e);
        this.attached.set(false);
        this.unwatch_host();
        if let Some((_, subscription)) = this.batch.borrow_mut().take() {
            drop(subscription);
        }
        this.is_playing.set(false);
        if this.visual.borrow_mut().take().is_some() {
            ElementComposition::set_element_child_visual(this, None);
        }
        *this.progress_set.borrow_mut() = None;
    }
}

#[ferroui_base::ferro_override]
impl LayoutableImpl for AnimatedIcon {
    fn measure_override(this: &Self, available_size: Size) -> Size {
        let visual_size = this.visual.borrow().as_ref().map(|v| v.size());
        if let Some(visual_size) = visual_size {
            // Uniform scaling to the available size; the natural size when it is unbounded.
            if visual_size.width <= 0.0 || visual_size.height <= 0.0 {
                return visual_size;
            }
            let width_scale = available_size.width / visual_size.width;
            let height_scale = available_size.height / visual_size.height;
            return match (width_scale.is_infinite(), height_scale.is_infinite()) {
                (true, true) => visual_size,
                (true, false) => Size::new(visual_size.width * height_scale, available_size.height),
                (false, true) => Size::new(available_size.width, visual_size.height * width_scale),
                (false, false) if height_scale > width_scale => {
                    Size::new(available_size.width, visual_size.height * width_scale)
                }
                (false, false) => Size::new(visual_size.width * height_scale, available_size.height),
            };
        }
        match this.fallback.borrow().clone() {
            Some(fallback) => {
                fallback.measure(available_size);
                fallback.desired_size()
            }
            None => Self::parent_measure_override(this, available_size),
        }
    }

    fn arrange_override(this: &Self, final_size: Size) -> Size {
        // A state change waits for the layout after it (WinUI's LayoutUpdated): a control that
        // goes to two states in a row plays the transition to the second only.
        this.play_pending_state();
        let visual = this.visual.borrow();
        if let Some(visual) = &*visual {
            let natural = visual.size();
            if natural.width > 0.0 && natural.height > 0.0 {
                let scale = (final_size.width / natural.width).min(final_size.height / natural.height);
                let arranged = Size::new(
                    (final_size.width / scale).min(natural.width),
                    (final_size.height / scale).min(natural.height),
                );
                let offset_x = (final_size.width - natural.width * scale) / 2.0;
                let offset_y = (final_size.height - natural.height * scale) / 2.0;
                let root = visual.root_visual();
                root.set_offset(Vector3D::new(offset_x, offset_y, 0.0));
                root.set_size(Vector::new(arranged.width, arranged.height));
                root.set_scale(Vector3D::new(scale, scale, 1.0));
            }
            return final_size;
        }
        drop(visual);
        match this.fallback.borrow().clone() {
            Some(fallback) => {
                fallback.arrange(Rect::from_size(final_size));
                final_size
            }
            None => Self::parent_arrange_override(this, final_size),
        }
    }
}

impl AnimatedIcon {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: IconElement::construct(),
            visual: RefCell::new(None),
            progress_set: RefCell::new(None),
            progress: Cell::new(0.0),
            fallback: RefCell::new(None),
            current_state: RefCell::new(String::new()),
            previous_state: RefCell::new(String::new()),
            pending_state: RefCell::new(None),
            queued_states: RefCell::new(VecDeque::new()),
            queue_behavior: Cell::new(AnimatedIconAnimationQueueBehavior::QueueOne),
            queue_length: Cell::new(4),
            is_playing: Cell::new(false),
            is_speed_up: Cell::new(false),
            previous_segment_length: Cell::new(1.0),
            duration_multiplier: Cell::new(1.0),
            speed_up_multiplier: Cell::new(7.0),
            batch: RefCell::new(None),
            host: RefCell::new(None),
            last_segment: RefCell::new((String::new(), String::new(), String::new())),
            attached: Cell::new(false),
        }
    }

    /// Creates an icon without a source.
    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// The animated visual the icon plays.
    pub fn source(&self) -> Option<Rc<dyn IAnimatedVisualSource>> {
        self.get_value(Self::source_property())
    }
    pub fn set_source(&self, value: Option<Rc<dyn IAnimatedVisualSource>>) {
        self.set_value(Self::source_property(), value);
    }
    /// The icon shown when the source has no visual.
    pub fn fallback_icon_source(&self) -> Option<Ref<IconSource>> {
        self.get_value(Self::fallback_icon_source_property())
    }
    pub fn set_fallback_icon_source(&self, value: Option<Ref<IconSource>>) {
        self.set_value(Self::fallback_icon_source_property(), value);
    }
    /// Whether the icon is mirrored in a right-to-left flow.
    pub fn mirrored_when_right_to_left(&self) -> bool {
        self.get_value(Self::mirrored_when_right_to_left_property())
    }
    pub fn set_mirrored_when_right_to_left(&self, value: bool) {
        self.set_value(Self::mirrored_when_right_to_left_property(), value);
    }

    /// The `AnimatedIcon.State` of `element` (`GetState`).
    pub fn get_state(element: &FerroObject) -> String {
        element.get_value(Self::state_property())
    }

    /// Sets the `AnimatedIcon.State` of `element` (`SetState`): the state the icons in it play to.
    pub fn set_state(element: &FerroObject, value: &str) {
        element.set_value(Self::state_property(), value.to_owned());
    }

    fn get_state_value(&self) -> String {
        self.get_value(Self::state_property())
    }

    /// The progress the icon shows, from 0 to 1, when it has no compositor (out of a visual
    /// tree); with one, the compositor animates it.
    pub fn progress(&self) -> f32 {
        self.progress.get()
    }

    /// Whether a transition plays.
    pub fn is_playing(&self) -> bool {
        self.is_playing.get()
    }

    /// The state the icon is in (after the transition that plays).
    pub fn current_state(&self) -> String {
        self.current_state.borrow().clone()
    }

    /// The name of the last transition looked up, with the markers it played from and to (empty
    /// when none): WinUI's test hooks `GetLastAnimationSegment`, `GetLastAnimationSegmentStart`
    /// and `GetLastAnimationSegmentEnd`.
    pub fn last_animation_segment(&self) -> (String, String, String) {
        self.last_segment.borrow().clone()
    }

    /// How a state that changes while a transition plays is treated (a test hook of WinUI).
    pub fn set_animation_queue_behavior(&self, behavior: AnimatedIconAnimationQueueBehavior) {
        self.queue_behavior.set(behavior);
    }

    /// Multiplies the duration of the transitions (a test hook of WinUI).
    pub fn set_duration_multiplier(&self, multiplier: f32) {
        self.duration_multiplier.set(multiplier);
    }

    /// The speed of a transition sped up for the next (a test hook of WinUI; 7 by default).
    pub fn set_speed_up_multiplier(&self, multiplier: f32) {
        self.speed_up_multiplier.set(multiplier);
    }

    /// The number of states queued at most (a test hook of WinUI; 4 by default).
    pub fn set_queue_length(&self, length: usize) {
        self.queue_length.set(length);
    }

    // --- the visual ------------------------------------------------------------------------

    fn on_source_property_changed(&self) {
        self.construct_visual();
        self.invalidate_measure();
    }

    /// Builds the visual of the source and shows it, or the fallback icon (WinUI's
    /// `ConstructVisual` and `InsertVisual`).
    fn construct_visual(&self) {
        if self.visual.borrow_mut().take().is_some() {
            ElementComposition::set_element_child_visual(self, None);
        }
        let source = self.source();
        if let Some(source) = &source {
            self.try_set_foreground_property(Some(&**source));
        }
        let compositor = if self.attached.get() {
            ElementComposition::get_element_visual(self).map(|v| v.compositor().clone())
        } else {
            None
        };
        let built = match (&source, &compositor) {
            (Some(source), Some(compositor)) => source.try_create_animated_visual(compositor),
            _ => None,
        };
        match (built, compositor) {
            (Some(visual), Some(compositor)) => {
                self.remove_fallback();
                let progress = compositor.create_property_set();
                progress.insert_scalar(PROGRESS_PROPERTY, self.progress.get());
                // Tie the visual's Progress to the icon's with an expression.
                let root = visual.root_visual();
                let tie = compositor.create_expression_animation_with("root.Progress");
                tie.set_reference_parameter("root", progress.clone());
                properties(&*root).start_animation(PROGRESS_PROPERTY, &*tie);
                ElementComposition::set_element_child_visual(self, Some(root));
                *self.progress_set.borrow_mut() = Some(progress);
                *self.visual.borrow_mut() = Some(visual);
                self.invalidate_measure();
            }
            _ => {
                *self.progress_set.borrow_mut() = None;
                self.set_fallback_icon();
            }
        }
    }

    /// Shows the element of the fallback icon source (`SetRootPanelChildToFallbackIcon`).
    fn set_fallback_icon(&self) {
        self.remove_fallback();
        let Some(element) = self.fallback_icon_source().and_then(|source| source.create_icon_element()) else {
            return;
        };
        self.visual_children().add(element.clone().upcast());
        self.logical_children().add(element.clone().upcast());
        *self.fallback.borrow_mut() = Some(element);
        self.invalidate_measure();
    }

    fn remove_fallback(&self) {
        if let Some(old) = self.fallback.borrow_mut().take() {
            self.logical_children().remove(&old.clone().upcast());
            self.visual_children().remove(&old.upcast());
            self.invalidate_measure();
        }
    }

    /// Gives the source the colour of the foreground (`TrySetForegroundProperty`).
    fn try_set_foreground_property(&self, source: Option<&dyn IAnimatedVisualSource>) {
        let Some(color) = self.foreground_color() else {
            return;
        };
        match source {
            Some(source) => set_foreground(source, color),
            None => {
                if let Some(source) = self.source() {
                    set_foreground(&*source, color);
                }
            }
        }
    }

    fn foreground_color(&self) -> Option<Color> {
        let brush = self.foreground()?;
        let solid = brush.as_solid_color_brush()?;
        Some(solid.color())
    }

    // --- states ----------------------------------------------------------------------------

    /// A state change plays after the next layout (WinUI waits for `LayoutUpdated`).
    fn on_state_property_changed(&self) {
        *self.pending_state.borrow_mut() = Some(self.get_state_value());
        if !self.attached.get() {
            self.play_pending_state();
            return;
        }
        self.invalidate_arrange();
        let weak = self.to_ref().downgrade();
        Dispatcher::ui_thread().post_local(
            move || {
                if let Some(this) = weak.upgrade() {
                    this.play_pending_state();
                }
            },
            DispatcherPriority::LOADED,
        );
    }

    /// `OnLayoutUpdatedAfterStateChanged`.
    fn play_pending_state(&self) {
        let Some(pending) = self.pending_state.borrow_mut().take() else {
            return;
        };
        let current = self.current_state.borrow().clone();
        match self.queue_behavior.get() {
            AnimatedIconAnimationQueueBehavior::Cut => {
                self.transition_and_update_states(&current, &pending, 1.0);
            }
            AnimatedIconAnimationQueueBehavior::QueueOne => {
                if self.is_playing.get() {
                    // Too many queued states: the queued transition cuts the one that plays.
                    if self.queued_states.borrow().len() >= self.queue_length.get() {
                        let front = self.queued_states.borrow().front().cloned();
                        if let Some(front) = front {
                            self.transition_and_update_states(&current, &front, 1.0);
                        }
                    }
                    self.queued_states.borrow_mut().push_back(pending);
                } else {
                    self.transition_and_update_states(&current, &pending, 1.0);
                }
            }
            AnimatedIconAnimationQueueBehavior::SpeedUpQueueOne => {
                if self.is_playing.get() {
                    if self.queued_states.borrow().len() >= self.queue_length.get() {
                        self.cancel_batch();
                        let front = self.queued_states.borrow().front().cloned();
                        if let Some(front) = front {
                            self.transition_and_update_states(&current, &front, self.speed_up_multiplier.get());
                        }
                        self.queued_states.borrow_mut().push_back(pending);
                    } else {
                        self.queued_states.borrow_mut().push_back(pending);
                        if !self.is_speed_up.get() {
                            self.cancel_batch();
                            self.is_speed_up.set(true);
                            let markers = self.markers();
                            let end_name = format!(
                                "{}{TRANSITION_INFIX}{current}{TRANSITION_END_SUFFIX}",
                                self.previous_state.borrow()
                            );
                            if let Some(end) = lookup(&markers, &end_name) {
                                self.play_segment(None, end as f32, false, self.speed_up_multiplier.get());
                            }
                        }
                    }
                } else {
                    self.transition_and_update_states(&current, &pending, 1.0);
                }
            }
        }
    }

    fn markers(&self) -> Vec<(String, f64)> {
        self.source()
            .and_then(|source| source.as_markers().map(|m| m.markers()))
            .unwrap_or_default()
    }

    /// `TransitionAndUpdateStates`: plays the transition and records the states; a queued state
    /// that was played leaves the queue.
    fn transition_and_update_states(&self, from: &str, to: &str, playback_multiplier: f32) {
        self.transition_states(from, to, playback_multiplier);
        *self.previous_state.borrow_mut() = from.to_owned();
        *self.current_state.borrow_mut() = to.to_owned();
        self.queued_states.borrow_mut().pop_front();
    }

    /// `TransitionStates`: the segment of the transition, or the marker the state is at.
    fn transition_states(&self, from: &str, to: &str, playback_multiplier: f32) {
        let Some(source) = self.source() else {
            return;
        };
        let Some(markers) = source.as_markers().map(|m| m.markers()) else {
            return;
        };
        let name = format!("{from}{TRANSITION_INFIX}{to}");
        let start_name = format!("{name}{TRANSITION_START_SUFFIX}");
        let end_name = format!("{name}{TRANSITION_END_SUFFIX}");
        let start = lookup(&markers, &start_name);
        let end = lookup(&markers, &end_name);
        let segment = match (start, end) {
            (Some(start), Some(end)) => {
                self.play_segment(Some(start as f32), end as f32, true, playback_multiplier);
                (start_name, end_name)
            }
            (None, Some(end)) => {
                self.cut_to(end as f32);
                (String::new(), end_name)
            }
            (Some(start), None) => {
                self.cut_to(start as f32);
                (start_name, String::new())
            }
            (None, None) => {
                if let Some(at) = lookup(&markers, &name) {
                    self.cut_to(at as f32);
                    (String::new(), name.clone())
                } else if let Some(at) = lookup(&markers, to) {
                    self.cut_to(at as f32);
                    (String::new(), to.to_owned())
                } else {
                    // A transition that ends in the state from elsewhere: cut to its end.
                    let fragment = format!("{TRANSITION_INFIX}{to}{TRANSITION_END_SUFFIX}");
                    if let Some((key, value)) = markers.iter().find(|(key, _)| key.contains(&fragment)) {
                        self.cut_to(*value as f32);
                        (String::new(), key.clone())
                    } else if let Ok(value) = to.parse::<f32>() {
                        // A number plays to that progress.
                        self.play_segment(None, value, true, playback_multiplier);
                        (String::new(), to.to_owned())
                    } else {
                        self.cut_to(0.0);
                        (String::new(), "0.0".to_owned())
                    }
                }
            }
        };
        *self.last_segment.borrow_mut() = (name, segment.0, segment.1);
    }

    /// Shows `progress` at once.
    fn cut_to(&self, progress: f32) {
        self.progress.set(progress);
        if let Some(set) = &*self.progress_set.borrow() {
            set.insert_scalar(PROGRESS_PROPERTY, progress);
        }
    }

    /// `PlaySegment`: animates the progress from `from` (or from where it is) to `to`, over the
    /// part of the visual's duration the segment covers.
    fn play_segment(&self, from: Option<f32>, to: f32, completes_queue: bool, playback_multiplier: f32) {
        let length = match from {
            Some(from) => (to - from).abs(),
            None => self.previous_segment_length.get(),
        };
        self.previous_segment_length.set(length);
        let duration = self.visual.borrow().as_ref().map_or(Duration::ZERO, |visual| {
            visual
                .duration()
                .mul_f64((length * self.duration_multiplier.get() / playback_multiplier.max(f32::MIN_POSITIVE)) as f64)
        });
        let set = self.progress_set.borrow().clone();
        let animations_enabled = self.get_platform_settings().is_none_or(|settings| settings.animations_enabled());
        match set {
            Some(set) if duration >= Duration::from_millis(20) && animations_enabled => {
                let compositor = set.compositor().clone();
                let animation = compositor.create_scalar_key_frame_animation();
                animation.set_duration(duration);
                if let Some(from) = from {
                    animation.insert_key_frame(0.0, from);
                }
                animation.insert_key_frame_with_easing(1.0, to, linear_easing());
                self.cancel_batch();
                let batch = compositor.create_scoped_batch(CompositionBatchTypes::ANIMATION);
                let weak = self.to_ref().downgrade();
                let subscription = batch.completed(move |_| {
                    if let Some(this) = weak.upgrade() {
                        this.on_animation_completed();
                    }
                });
                self.is_playing.set(true);
                self.progress.set(to);
                set.start_animation(PROGRESS_PROPERTY, &*animation);
                batch.end();
                *self.batch.borrow_mut() = Some((batch, subscription));
            }
            _ => {
                self.cut_to(to);
                let _ = completes_queue;
                self.on_animation_completed();
            }
        }
    }

    fn cancel_batch(&self) {
        if let Some((_, subscription)) = self.batch.borrow_mut().take() {
            drop(subscription);
        }
    }

    /// `OnAnimationCompleted`: the next queued state plays.
    fn on_animation_completed(&self) {
        self.cancel_batch();
        self.is_playing.set(false);
        let next = self.queued_states.borrow().front().cloned();
        let Some(next) = next else {
            self.is_speed_up.set(false);
            return;
        };
        let current = self.current_state.borrow().clone();
        match self.queue_behavior.get() {
            AnimatedIconAnimationQueueBehavior::Cut => {}
            AnimatedIconAnimationQueueBehavior::QueueOne => {
                self.transition_and_update_states(&current, &next, 1.0);
            }
            AnimatedIconAnimationQueueBehavior::SpeedUpQueueOne => {
                let multiplier = if self.queued_states.borrow().len() == 1 || !self.is_speed_up.get() {
                    1.0
                } else {
                    self.speed_up_multiplier.get()
                };
                self.transition_and_update_states(&current, &next, multiplier);
            }
        }
    }

    // --- the host --------------------------------------------------------------------------

    /// Follows the states of the control that holds the icon, when nothing sets its state
    /// (see the deviation in the type documentation).
    fn watch_host(&self) {
        self.unwatch_host();
        if !self.get_state_value().is_empty() {
            return;
        }
        let Some(host) = find_host(self) else {
            return;
        };
        let weak = self.to_ref().downgrade();
        let host_weak = host.downgrade();
        let token = host.classes().add_collection_changed(Rc::new(move |_| {
            if let (Some(this), Some(host)) = (weak.upgrade(), host_weak.upgrade()) {
                this.set_value_with_priority(Self::state_property(), host_state(&host), BindingPriority::Style);
            }
        }));
        self.set_value_with_priority(Self::state_property(), host_state(&host), BindingPriority::Style);
        *self.host.borrow_mut() = Some((host.downgrade(), token));
    }

    fn unwatch_host(&self) {
        if let Some((host, token)) = self.host.borrow_mut().take() {
            if let Some(host) = host.upgrade() {
                host.classes().remove_collection_changed(token);
            }
        }
    }
}

fn lookup(markers: &[(String, f64)], name: &str) -> Option<f64> {
    markers.iter().find(|(key, _)| key == name).map(|(_, value)| *value)
}

fn set_foreground(source: &dyn IAnimatedVisualSource, color: Color) {
    if let Some(markers) = source.as_markers() {
        markers.set_color_property("Foreground", color);
    }
}

/// The nearest ancestor of `icon` whose states an icon in it follows.
fn find_host(icon: &AnimatedIcon) -> Option<Ref<Control>> {
    let mut parent = icon.visual_parent();
    while let Some(visual) = parent {
        if visual.is::<Button>() || visual.is::<ListBoxItem>() || visual.is::<NavigationViewItemBase>() {
            return visual.downcast::<Control>().ok();
        }
        parent = visual.visual_parent();
    }
    None
}

/// The state of `host` as WinUI's templates name it.
fn host_state(host: &Control) -> String {
    let classes = host.classes();
    let base = if classes.contains(":disabled") {
        "Normal"
    } else if classes.contains(":pressed") {
        "Pressed"
    } else if classes.contains(":pointerover") {
        "PointerOver"
    } else {
        "Normal"
    };
    if host.is::<ToggleButton>() {
        let suffix = if classes.contains(":indeterminate") {
            "Indeterminate"
        } else if classes.contains(":checked") {
            "On"
        } else {
            "Off"
        };
        format!("{base}{suffix}")
    } else {
        base.to_owned()
    }
}

/// The description of an [`AnimatedIcon`] (WinUI's `AnimatedIconSource`).
#[repr(C)]
pub struct AnimatedIconSource {
    base: IconSource,
}

ferro_class!(AnimatedIconSource: IconSource);
ferro_class_info!(AnimatedIconSource {
    new: AnimatedIconSource::new,
    markup: { namespace: "FerroUI.Controls" },
});
ferro_impl_classes!(AnimatedIconSource: FerroObjectImpl);

#[ferroui_base::ferro_override]
impl IconSourceImpl for AnimatedIconSource {
    fn create_icon_element_core(this: &Self) -> Option<Ref<IconElement>> {
        let icon = AnimatedIcon::new();
        icon.set_source(this.source());
        icon.set_fallback_icon_source(this.fallback_icon_source());
        icon.set_mirrored_when_right_to_left(this.mirrored_when_right_to_left());
        Some(icon.upcast())
    }

    fn get_icon_element_property_core(
        this: &Self,
        property: &'static FerroProperty,
    ) -> Option<&'static FerroProperty> {
        if property == Self::source_property().as_property() {
            Some(AnimatedIcon::source_property().as_property())
        } else if property == Self::fallback_icon_source_property().as_property() {
            Some(AnimatedIcon::fallback_icon_source_property().as_property())
        } else if property == Self::mirrored_when_right_to_left_property().as_property() {
            Some(AnimatedIcon::mirrored_when_right_to_left_property().as_property())
        } else {
            Self::parent_get_icon_element_property_core(this, property)
        }
    }
}

ferro_properties! { impl AnimatedIconSource {
    ferro_property!(
        /// Defines the `Source` property.
        pub fn source_property() -> StyledProperty<Option<Rc<dyn IAnimatedVisualSource>>> {
            FerroProperty::register::<AnimatedIconSource, _>("Source", None)
        }
    );
    ferro_property!(
        /// Defines the `FallbackIconSource` property.
        pub fn fallback_icon_source_property() -> StyledProperty<Option<Ref<IconSource>>> {
            FerroProperty::register::<AnimatedIconSource, _>("FallbackIconSource", None)
        }
    );
    ferro_property!(
        /// Defines the `MirroredWhenRightToLeft` property.
        pub fn mirrored_when_right_to_left_property() -> StyledProperty<bool> {
            FerroProperty::register::<AnimatedIconSource, _>("MirroredWhenRightToLeft", false)
        }
    );
} }

impl AnimatedIconSource {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    pub fn construct() -> Self {
        Self { base: IconSource::construct() }
    }

    /// Creates a source without an animated visual.
    pub fn new() -> Ref<Self> {
        instantiate(Self::construct())
    }

    /// The animated visual of the icons.
    pub fn source(&self) -> Option<Rc<dyn IAnimatedVisualSource>> {
        self.get_value(Self::source_property())
    }
    pub fn set_source(&self, value: Option<Rc<dyn IAnimatedVisualSource>>) {
        self.set_value(Self::source_property(), value);
    }
    /// The icon the icons show when the source has no visual.
    pub fn fallback_icon_source(&self) -> Option<Ref<IconSource>> {
        self.get_value(Self::fallback_icon_source_property())
    }
    pub fn set_fallback_icon_source(&self, value: Option<Ref<IconSource>>) {
        self.set_value(Self::fallback_icon_source_property(), value);
    }
    /// Whether the icons are mirrored in a right-to-left flow.
    pub fn mirrored_when_right_to_left(&self) -> bool {
        self.get_value(Self::mirrored_when_right_to_left_property())
    }
    pub fn set_mirrored_when_right_to_left(&self, value: bool) {
        self.set_value(Self::mirrored_when_right_to_left_property(), value);
    }
}
