use super::window_layout_arena::{
    self, LayoutConstraints, FLAG_ARRANGE_MOVED_ONLY, FLAG_ARRANGE_VALID, FLAG_ATTACHING,
    FLAG_MEASURE_VALID, FLAG_MEASURING, FLAG_SUBTREE_MEASURE_INVALID,
};
use super::{EffectiveViewportChangedEventArgs, ILayoutManager, LayoutHelper, MinMax};
use crate::reactive::{Disposable, Subscription};
use crate::styling::{Container, ContainerSizing};
use crate::utilities::{HandlerList, MathUtilities, OptionCell};
use crate::{
    ferro_class, ferro_property, instantiate, DirectProperty, FerroObjectImpl, FerroObjectImplExt, FerroProperty,
    FerroPropertyChangedEventArgs, ObjectType, Point, PropertyChangeHandler, Rect, Ref, Size, StyledElementImpl,
    StyledElementImplExt, StyledProperty, StyledPropertyOptions, Thickness, Upcast, Visual, VisualImpl, VisualImplExt,
    VisualTreeAttachmentEventArgs,
};
use std::cell::OnceCell;
use std::rc::Rc;

/// Defines how a control aligns itself horizontally in its parent control.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum HorizontalAlignment {
    /// The control stretches to fill the width of the parent control.
    #[default]
    Stretch,
    /// The control aligns itself to the left of the parent control.
    Left,
    /// The control centers itself in the parent control.
    Center,
    /// The control aligns itself to the right of the parent control.
    Right,
}

/// Defines how a control aligns itself vertically in its parent control.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum VerticalAlignment {
    /// The control stretches to fill the height of the parent control.
    #[default]
    Stretch,
    /// The control aligns itself to the top of the parent control.
    Top,
    /// The control centers itself within the parent control.
    Center,
    /// The control aligns itself to the bottom of the parent control.
    Bottom,
}

/// Implements layout-related functionality for a control.
///
/// Hot layout state (`desired_size`, `previous_measure`, `measure_hold`, `previous_arrange`,
/// cached constraints, and packed layout validity flags) lives contiguously in the window's
/// [`WindowLayoutArena`](window_layout_arena::WindowLayoutArena) indexed via `Visual`'s 8-byte
/// `LayoutNodeId`.
#[repr(C)]
pub struct Layoutable {
    base: Visual,
    // Not upstream (section 9.107): the events few elements have a handler for and the
    // subscription their handlers need, made with the first handler.
    rare: OnceCell<Box<LayoutableEvents>>,
}

/// The events of a layoutable element few elements have a handler for
/// (`Layoutable::rare`), with the subscription to the layout manager that the handlers of
/// `layout_updated` need while the element is in a tree.
#[derive(Default)]
struct LayoutableEvents {
    effective_viewport_changed: HandlerList<dyn Fn(&EffectiveViewportChangedEventArgs)>,
    layout_updated: HandlerList<dyn Fn()>,
    layout_updated_subscription: OptionCell<(Rc<dyn ILayoutManager>, u64)>,
}


ferro_class! {
    Layoutable: Visual, virtuals LayoutableImpl: VisualImpl {
        /// Creates the visual children of the control, if necessary.
        fn apply_template(this);
        /// The default implementation of the control's measure pass.
        ///
        /// This calculates the desired size taking into account the control's
        /// margin and min/max/explicit size, and calls `measure_override` for
        /// the content. Usually `measure_override` is what you want to
        /// override.
        fn measure_core(this, available_size: Size) -> Size;
        /// Measures the control and its child elements as part of a layout
        /// pass. Returns the size the control would like to be.
        fn measure_override(this, available_size: Size) -> Size;
        /// The range of constraints, around the one `measure_override` was just given, over which
        /// it returns the same size and leaves the descendants as they are, or `None` when only
        /// that constraint is known to. An addition (desktop-performance.md section 9.15): an
        /// element is not measured again at an available size inside the hold.
        ///
        /// A hold describes one `measure_override`, and is inherited only with it (section
        /// 9.57): a class that overrides `measure_override` and not this member holds nothing,
        /// whatever its base class holds, and so does a class whose implementation is a plain
        /// `impl` without this member. A class that states it overrides neither
        /// (`ferro_impl_classes!`, `ferro_overrides!`) has the hold of its base class; where
        /// that is the measure of `Layoutable` itself, which gives every visual child the
        /// constraint and returns the largest desired size, it is what all the visible
        /// children hold.
        fn measure_hold_override(this, constraint: Size) -> Option<crate::layout::MeasureHold>,
            follows measure_override else Layoutable::holds_nothing;
        /// The default implementation of the control's arrange pass.
        ///
        /// This calculates the final bounds taking into account the control's
        /// margin, alignment and size constraints, and calls
        /// `arrange_override` for the content. Usually `arrange_override` is
        /// what you want to override.
        fn arrange_core(this, final_rect: Rect);
        /// Positions child elements as part of a layout pass. Returns the
        /// size used.
        fn arrange_override(this, final_size: Size) -> Size;
        /// Called by `invalidate_measure`.
        fn on_measure_invalidated(this);
    }
}
crate::ferro_class_info!(Layoutable { new: Layoutable::new });

crate::ferro_overrides! { impl FerroObjectImpl for Layoutable {
    // The handler leaves where the property is not one it named (`reacts_to`).
    inherited_reactions: crate::InheritedReactions::to(|property| {
        property.has_change_handler(PropertyChangeHandler::Layoutable).into()
    });

    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);

        const HANDLER: PropertyChangeHandler = PropertyChangeHandler::Layoutable;
        if !change.reaches(HANDLER) {
            return;
        }

        if change.is_for(HANDLER, Visual::is_visible_property().as_property()) {
            this.set_desired_size(Size::default());

            // All changes to visibility cause the parent element to be notified.
            if let Some(parent) = this.visual_parent() {
                if let Some(parent) = parent.downcast_ref::<Layoutable>() {
                    parent.child_desired_size_changed(this);
                }
            }

            if change.get_new_value::<bool>() {
                // We only invalidate ourselves when visibility is changed to true.
                this.invalidate_measure();

                // If any descendant had its measure/arrange invalidated while
                // we were hidden, they will need to be registered with the
                // layout manager now that they are again effectively visible.
                if let Some(layout_root) = this.get_layout_root() {
                    let manager = layout_root.layout_manager();
                    if let Some(children) = this.visual_children_snapshot() {
                        for child in children.iter() {
                            if let Some(child) = child.downcast_ref::<Layoutable>() {
                                child.ancestor_became_visible(&*manager);
                            }
                        }
                    }
                }
            }
        }
    }
} }

impl StyledElementImpl for Layoutable {
    fn invalidate_styles(this: &Self, recurse: bool) {
        Self::parent_invalidate_styles(this, recurse);
        this.invalidate_measure();
    }

    fn on_control_theme_changed(this: &Self) {
        Self::parent_on_control_theme_changed(this);
        this.invalidate_measure();
    }

    fn on_templated_parent_control_theme_changed(this: &Self) {
        Self::parent_on_templated_parent_control_theme_changed(this);
        this.invalidate_measure();
    }
}

impl VisualImpl for Layoutable {
    /// `render` is the one of the base class, and so is what a new size does to it: a class
    /// that draws nothing is not drawn again when it is resized (section 9.89).
    fn resize_changes_drawing(this: &Self, old: Size, new: Size) -> bool {
        Self::parent_resize_changes_drawing(this, old, new)
    }

    fn on_attached_to_visual_tree_core(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        let target_arena = this
            .visual_parent()
            .map(|p| p.layout_node().arena_id)
            .filter(|&id| id != 0)
            .unwrap_or_else(|| e.presentation_source().layout_root().layout_manager().layout_arena_id());
        if target_arena != 0 {
            this.ensure_layout_node_in_arena(target_arena);
        }
        this.set_attaching_to_visual_tree(true);
        Self::parent_on_attached_to_visual_tree_core(this, e);
        this.set_attaching_to_visual_tree(false);

        if let Some(root) = this.get_layout_root() {
            let manager = root.layout_manager();
            if this.has_layout_updated_handlers() {
                this.subscribe_layout_updated(manager.clone());
            }
            if this.has_effective_viewport_handlers() {
                manager.register_effective_viewport_listener(this);
            }
        }
    }

    fn on_detached_from_visual_tree_core(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        if let Some(root) = this.get_layout_root() {
            this.unsubscribe_layout_updated();
            if this.has_effective_viewport_handlers() {
                root.layout_manager().unregister_effective_viewport_listener(this);
            }
        }
        Self::parent_on_detached_from_visual_tree_core(this, e);
    }

    fn on_visual_parent_changed(this: &Self, old_parent: Option<&Ref<Visual>>, new_parent: Option<&Ref<Visual>>) {
        LayoutHelper::invalidate_self_and_children_measure(this);
        Self::parent_on_visual_parent_changed(this, old_parent, new_parent);
    }
}

impl LayoutableImpl for Layoutable {
    fn apply_template(_this: &Self) {}

    fn measure_core(this: &Self, available_size: Size) -> Size {
        this.apply_styling();

        if !this.is_visible() {
            return Size::default();
        }

        let mut margin = this.margin();
        let use_layout_rounding = this.use_layout_rounding();
        let mut scale = 1.0;

        if use_layout_rounding {
            scale = LayoutHelper::get_layout_scale(this);
            margin = LayoutHelper::round_layout_thickness(margin, scale);
        }

        this.apply_template();

        let winui_measure_rounding = use_layout_rounding && this.use_winui_measure_rounding();
        let mut content_available = available_size.deflate(margin);
        let mut min_max = MinMax::new(this);
        if winui_measure_rounding {
            (min_max, content_available) = LayoutHelper::winui_measure_inputs(min_max, content_available, scale);
        }
        let constrained_size = LayoutHelper::apply_layout_constraints_min_max(min_max, content_available);

        let mut container_sizing = ContainerSizing::Normal;
        // Only a container that is queried has a provider to tell its size: the sizing is asked
        // first, which is kept, and the provider only of such a container.
        let sizing = this.container_sizing();
        if sizing != ContainerSizing::Normal {
            if let Some(query_provider) = Container::get_query_provider(this) {
                container_sizing = sizing;
                query_provider.set_size(constrained_size.width, constrained_size.height, container_sizing);
            }
        }

        let measured = this.measure_override(constrained_size);
        // Without a hold of its own an element holds at the constraint it got: an axis fixed by an
        // explicit size (or equal limits) gives `measure_override` that constraint at every
        // available size, so it holds there for all of them (section 9.15).
        // The ordinary hold maps constraint ranges back to available sizes by
        // adding the margins. The pixel floor changes that mapping.
        let hold = if container_sizing == ContainerSizing::Normal && !winui_measure_rounding {
            Some(this.measure_hold_override(constrained_size).unwrap_or_else(|| crate::layout::MeasureHold::exactly(constrained_size)))
        } else {
            None
        };

        let mut width = MathUtilities::clamp(measured.width, min_max.min_width, min_max.max_width);
        let mut height = MathUtilities::clamp(measured.height, min_max.min_height, min_max.max_height);

        match container_sizing {
            ContainerSizing::Normal => {}
            ContainerSizing::Width => {
                width = if constrained_size.width.is_infinite() { width } else { constrained_size.width };
            }
            ContainerSizing::Height => {
                width = measured.width;
                height = if constrained_size.height.is_infinite() { height } else { constrained_size.height };
            }
            ContainerSizing::WidthAndHeight => {
                width = if constrained_size.width.is_infinite() { width } else { constrained_size.width };
                height = if constrained_size.height.is_infinite() { height } else { constrained_size.height };
            }
        }

        if use_layout_rounding {
            let size = Size::new(width, height);
            let rounded = if winui_measure_rounding {
                LayoutHelper::round_winui_size_cold(size, scale)
            } else {
                LayoutHelper::round_layout_size_up(size, scale)
            };
            width = rounded.width;
            height = rounded.height;
        }

        width += margin.left + margin.right;
        height += margin.top + margin.bottom;

        // The hold of the constraint, in the space of the available size (section 9.15).
        if let Some(hold) = hold {
            let valid = min_max.min_width <= min_max.max_width && min_max.min_height <= min_max.max_height;
            // An axis whose desired size is cut to the available size holds at that available
            // size, and the other axis over its range (section 9.86).
            use crate::layout::measure_hold::map_axis_or_its_size;
            let (across, along) = (margin.left + margin.right, margin.top + margin.bottom);
            let width_range = map_axis_or_its_size(
                hold.width, across, min_max.min_width, min_max.max_width, width, available_size.width,
                constrained_size.width);
            let height_range = map_axis_or_its_size(
                hold.height, along, min_max.min_height, min_max.max_height, height, available_size.height,
                constrained_size.height);
            if let (true, Some(width_range), Some(height_range)) = (valid, width_range, height_range) {
                let node = this.ensure_layout_node();
                window_layout_arena::set_measure_hold(
                    node,
                    Some(crate::layout::MeasureHold::new(width_range, height_range)),
                );
            }
        }

        if width > available_size.width {
            width = available_size.width;
        }
        if height > available_size.height {
            height = available_size.height;
        }
        if width < 0.0 {
            width = 0.0;
        }
        if height < 0.0 {
            height = 0.0;
        }

        Size::new(width, height)
    }

    /// The hold of the measure below: every visual child gets the constraint, and the result is
    /// the largest desired size, so the measure holds wherever all the visible children do (and
    /// everywhere without one). A child that is not visible has no desired size at any
    /// constraint.
    fn measure_hold_override(this: &Self, _constraint: Size) -> Option<crate::layout::MeasureHold> {
        let mut hold = crate::layout::MeasureHold::ANY;
        if let Some(children) = this.visual_children_snapshot() {
            for visual in children.iter() {
                if let Some(layoutable) = visual.downcast_ref::<Layoutable>() {
                    if layoutable.is_visible() {
                        hold = hold.intersect(layoutable.measure_hold()?)?;
                    }
                }
            }
        }
        Some(hold)
    }

    fn measure_override(this: &Self, available_size: Size) -> Size {
        let mut width: f64 = 0.0;
        let mut height: f64 = 0.0;

        if let Some(children) = this.visual_children_snapshot() {
            for visual in children.iter() {
                if let Some(layoutable) = visual.downcast_ref::<Layoutable>() {
                    layoutable.measure(available_size);
                    let child_size = layoutable.desired_size();
                    if child_size.width > width {
                        width = child_size.width;
                    }
                    if child_size.height > height {
                        height = child_size.height;
                    }
                }
            }
        }

        Size::new(width, height)
    }

    fn arrange_core(this: &Self, final_rect: Rect) {
        if !this.is_visible() {
            return;
        }

        let use_layout_rounding = this.use_layout_rounding();
        let scale = LayoutHelper::get_layout_scale(this);

        let mut margin = this.margin();
        let mut origin_x = final_rect.x + margin.left;
        let mut origin_y = final_rect.y + margin.top;

        // Margin has to be treated separately because the layout rounding
        // function is not linear: f(a + b) != f(a) + f(b). If the margin isn't
        // pre-rounded some sizes will be offset by 1 pixel in certain scales.
        if use_layout_rounding {
            margin = LayoutHelper::round_layout_thickness(margin, scale);
        }

        let available_width = (final_rect.width - margin.left - margin.right).max(0.0);
        let available_height = (final_rect.height - margin.top - margin.bottom).max(0.0);
        let mut available_size_minus_margins = Size::new(available_width, available_height);

        let horizontal_alignment = this.horizontal_alignment();
        let vertical_alignment = this.vertical_alignment();
        let mut size = available_size_minus_margins;
        let desired_size = this.desired_size();

        if horizontal_alignment != HorizontalAlignment::Stretch {
            size = size.with_width(size.width.min(desired_size.width - margin.left - margin.right));
        }
        if vertical_alignment != VerticalAlignment::Stretch {
            size = size.with_height(size.height.min(desired_size.height - margin.top - margin.bottom));
        }

        let winui_measure_rounding = use_layout_rounding && this.use_winui_measure_rounding();
        if winui_measure_rounding {
            (size, available_size_minus_margins) =
                LayoutHelper::winui_arrange_sizes(MinMax::new(this), size, available_size_minus_margins, scale);
        } else {
            size = LayoutHelper::apply_layout_constraints_min_max(MinMax::new(this), size);
        }

        if use_layout_rounding && !winui_measure_rounding {
            size = LayoutHelper::round_layout_size_up(size, scale);
            available_size_minus_margins = LayoutHelper::round_layout_size_up(available_size_minus_margins, scale);
        }

        // Deviation (DEVIATIONS.md, Layout): upstream arranges the inside of an element again
        // whenever its rectangle changes. An element that only moves is given the size it was
        // given before, and nothing that the arrangement of its inside reads has changed since,
        // or the element would not be valid: the size it took then is the size it takes now, and
        // its children are where they were. A scroll moves a content of a thousand rows without
        // a visit to one of them (section 9.74).
        size = if window_layout_arena::get_flag(this.layout_node(), FLAG_ARRANGE_MOVED_ONLY) {
            this.bounds().size()
        } else {
            this.arrange_override(size).constrain(size)
        };

        match horizontal_alignment {
            HorizontalAlignment::Center | HorizontalAlignment::Stretch => {
                origin_x += (available_size_minus_margins.width - size.width) / 2.0;
            }
            HorizontalAlignment::Right => origin_x += available_size_minus_margins.width - size.width,
            HorizontalAlignment::Left => {}
        }

        match vertical_alignment {
            VerticalAlignment::Center | VerticalAlignment::Stretch => {
                origin_y += (available_size_minus_margins.height - size.height) / 2.0;
            }
            VerticalAlignment::Bottom => origin_y += available_size_minus_margins.height - size.height,
            VerticalAlignment::Top => {}
        }

        let mut origin = Point::new(origin_x, origin_y);
        if winui_measure_rounding {
            origin = LayoutHelper::round_winui_point(origin, scale);
        } else if use_layout_rounding {
            origin = LayoutHelper::round_layout_point(origin, scale);
        }

        this.set_bounds(Rect::from_position_size(origin, size));
    }

    fn arrange_override(this: &Self, final_size: Size) -> Size {
        let arrange_rect = Rect::from_size(final_size);
        if let Some(children) = this.visual_children_snapshot() {
            for visual in children.iter() {
                if let Some(layoutable) = visual.downcast_ref::<Layoutable>() {
                    layoutable.arrange(arrange_rect);
                }
            }
        }
        final_size
    }

    fn on_measure_invalidated(_this: &Self) {}
}

/// Whether any element has had a value of `UseWinUiMeasureRounding`: until then every element
/// has the default, and the layout reads no property for it.
static WINUI_MEASURE_ROUNDING_SET: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

crate::ferro_properties! { impl Layoutable {
    ferro_property!(
        /// Defines the `DesiredSize` property.
        pub fn desired_size_property() -> DirectProperty<Layoutable, Size> {
            FerroProperty::register_direct::<Layoutable, _>("DesiredSize", |o| o.desired_size(), None, Size::default())
        }
    );

    ferro_property!(
        /// Defines the `Width` property.
        pub fn width_property() -> StyledProperty<f64> {
            FerroProperty::register_with::<Layoutable, _>(
                "Width",
                StyledPropertyOptions::new(f64::NAN).validate(Layoutable::validate_dimension),
            )
        }
    );

    ferro_property!(
        /// Defines the `Height` property.
        pub fn height_property() -> StyledProperty<f64> {
            FerroProperty::register_with::<Layoutable, _>(
                "Height",
                StyledPropertyOptions::new(f64::NAN).validate(Layoutable::validate_dimension),
            )
        }
    );

    ferro_property!(
        /// Defines the `MinWidth` property.
        pub fn min_width_property() -> StyledProperty<f64> {
            FerroProperty::register_with::<Layoutable, _>(
                "MinWidth",
                StyledPropertyOptions::new(0.0).validate(Layoutable::validate_minimum_dimension),
            )
        }
    );

    ferro_property!(
        /// Defines the `MaxWidth` property.
        pub fn max_width_property() -> StyledProperty<f64> {
            FerroProperty::register_with::<Layoutable, _>(
                "MaxWidth",
                StyledPropertyOptions::new(f64::INFINITY).validate(Layoutable::validate_maximum_dimension),
            )
        }
    );

    ferro_property!(
        /// Defines the `MinHeight` property.
        pub fn min_height_property() -> StyledProperty<f64> {
            FerroProperty::register_with::<Layoutable, _>(
                "MinHeight",
                StyledPropertyOptions::new(0.0).validate(Layoutable::validate_minimum_dimension),
            )
        }
    );

    ferro_property!(
        /// Defines the `MaxHeight` property.
        pub fn max_height_property() -> StyledProperty<f64> {
            FerroProperty::register_with::<Layoutable, _>(
                "MaxHeight",
                StyledPropertyOptions::new(f64::INFINITY).validate(Layoutable::validate_maximum_dimension),
            )
        }
    );

    ferro_property!(
        /// Defines the `Margin` property.
        pub fn margin_property() -> StyledProperty<Thickness> {
            FerroProperty::register_with::<Layoutable, _>(
                "Margin",
                StyledPropertyOptions::new(Thickness::default()).validate(Layoutable::validate_thickness),
            )
        }
    );

    ferro_property!(
        /// Defines the `HorizontalAlignment` property.
        pub fn horizontal_alignment_property() -> StyledProperty<HorizontalAlignment> {
            FerroProperty::register::<Layoutable, _>("HorizontalAlignment", HorizontalAlignment::Stretch)
        }
    );

    ferro_property!(
        /// Defines the `VerticalAlignment` property.
        pub fn vertical_alignment_property() -> StyledProperty<VerticalAlignment> {
            FerroProperty::register::<Layoutable, _>("VerticalAlignment", VerticalAlignment::Stretch)
        }
    );

    ferro_property!(
        /// Defines the `UseLayoutRounding` property.
        pub fn use_layout_rounding_property() -> StyledProperty<bool> {
            FerroProperty::register_with::<Layoutable, _>(
                "UseLayoutRounding",
                StyledPropertyOptions::new(true).inherits(true),
            )
        }
    );

    ferro_property!(
        /// Defines the inherited `UseWinUiMeasureRounding` property.
        ///
        /// When layout rounding is enabled, this uses WinUI's physical-pixel
        /// rounding for layout sizes, offsets and border insets.
        pub fn use_winui_measure_rounding_property() -> StyledProperty<bool> {
            FerroProperty::register_with::<Layoutable, _>(
                "UseWinUiMeasureRounding",
                StyledPropertyOptions::new(false).inherits(true),
            )
        }
    );
} }

impl Layoutable {
    /// The hold of a class that overrides `measure_override` and not `measure_hold_override`:
    /// none, whatever its base class holds (the fallback of the member in the class declaration).
    pub(crate) fn holds_nothing(&self, _constraint: Size) -> Option<crate::layout::MeasureHold> {
        None
    }

    fn static_constructor() {
        PropertyChangeHandler::Layoutable.reacts_to(&[Visual::is_visible_property().as_property()]);
        // The first value of the WinUI rounding option anywhere turns on its reads.
        Self::use_winui_measure_rounding_property()
            .changed()
            .add_class_handler::<Layoutable>(|_, _| {
                WINUI_MEASURE_ROUNDING_SET.store(true, std::sync::atomic::Ordering::Relaxed);
            })
            .detach();
        Self::affects_measure::<Layoutable>(&[
            Self::width_property().as_property(),
            Self::height_property().as_property(),
            Self::min_width_property().as_property(),
            Self::max_width_property().as_property(),
            Self::min_height_property().as_property(),
            Self::max_height_property().as_property(),
            Self::margin_property().as_property(),
            Self::horizontal_alignment_property().as_property(),
            Self::vertical_alignment_property().as_property(),
            // Upstream measures with the new rounding at the next measure at another size; with
            // measure holds that measure may not come, so the change invalidates the measure
            // (desktop-performance.md section 9.15).
            Self::use_layout_rounding_property().as_property(),
            Self::use_winui_measure_rounding_property().as_property(),
        ]);
    }

    fn validate_dimension(value: &f64) -> bool {
        value.is_nan() || Self::validate_minimum_dimension(value)
    }

    fn validate_minimum_dimension(value: &f64) -> bool {
        *value != f64::INFINITY && Self::validate_maximum_dimension(value)
    }

    fn validate_maximum_dimension(value: &f64) -> bool {
        *value >= 0.0
    }

    fn validate_thickness(value: &Thickness) -> bool {
        value.left.is_finite() && value.top.is_finite() && value.right.is_finite() && value.bottom.is_finite()
    }

    /// Creates the class data; see [`crate::FerroObject::construct`].
    // Inlined into `Interactive::construct`, its one caller outside tests (see there).
    #[inline]
    pub fn construct() -> Self {
        Self { base: Visual::construct(), rare: OnceCell::new() }
    }

    pub fn new() -> Ref<Self> {
        instantiate(Self::construct())
    }

    #[inline]
    pub(crate) fn subtree_measure_invalid(&self) -> bool {
        window_layout_arena::get_flag(self.layout_node(), FLAG_SUBTREE_MEASURE_INVALID)
    }

    #[inline]
    pub(crate) fn set_subtree_measure_invalid(&self, value: bool) {
        if value || self.layout_node().is_some() {
            let node = self.ensure_layout_node();
            window_layout_arena::set_flag(node, FLAG_SUBTREE_MEASURE_INVALID, value);
        }
    }

    #[inline]
    fn set_attaching_to_visual_tree(&self, value: bool) {
        if value || self.layout_node().is_some() {
            let node = self.ensure_layout_node();
            window_layout_arena::set_flag(node, FLAG_ATTACHING, value);
        }
    }

    #[inline]
    fn is_attaching_to_visual_tree(&self) -> bool {
        window_layout_arena::get_flag(self.layout_node(), FLAG_ATTACHING)
    }

    // --- events -----------------------------------------------------------

    /// Occurs when the element's effective viewport changes.
    pub fn effective_viewport_changed(
        &self,
        handler: impl Fn(&EffectiveViewportChangedEventArgs) + 'static,
    ) -> Subscription {
        if !self.has_effective_viewport_handlers() && !self.is_attaching_to_visual_tree() {
            if let Some(root) = self.get_layout_root() {
                root.layout_manager().register_effective_viewport_listener(self);
            }
        }
        let token = self.rare_events().effective_viewport_changed.add(Rc::new(handler));
        let weak = self.to_ref().downgrade();
        Subscription::new(Disposable::create(move || {
            if let Some(this) = weak.upgrade() {
                this.rare_events().effective_viewport_changed.remove(token);
                if !this.has_effective_viewport_handlers() {
                    if let Some(root) = this.get_layout_root() {
                        root.layout_manager().unregister_effective_viewport_listener(&this);
                    }
                }
            }
        }))
    }

    /// Occurs when a layout pass completes for the control.
    pub fn layout_updated(&self, handler: impl Fn() + 'static) -> Subscription {
        if !self.has_layout_updated_handlers() && !self.is_attaching_to_visual_tree() {
            if let Some(root) = self.get_layout_root() {
                self.subscribe_layout_updated(root.layout_manager());
            }
        }
        let token = self.rare_events().layout_updated.add(Rc::new(handler));
        let weak = self.to_ref().downgrade();
        Subscription::new(Disposable::create(move || {
            if let Some(this) = weak.upgrade() {
                this.rare_events().layout_updated.remove(token);
                if !this.has_layout_updated_handlers() {
                    this.unsubscribe_layout_updated();
                }
            }
        }))
    }

    /// What few elements have, made with the first of it.
    fn rare_events(&self) -> &LayoutableEvents {
        self.rare.get_or_init(Default::default)
    }

    fn has_effective_viewport_handlers(&self) -> bool {
        self.rare.get().is_some_and(|rare| !rare.effective_viewport_changed.is_empty())
    }

    fn has_layout_updated_handlers(&self) -> bool {
        self.rare.get().is_some_and(|rare| !rare.layout_updated.is_empty())
    }

    fn subscribe_layout_updated(&self, manager: Rc<dyn ILayoutManager>) {
        let rare = self.rare_events();
        if rare.layout_updated_subscription.is_some() {
            return;
        }
        let weak = self.to_ref().downgrade();
        let token = manager.add_layout_updated(Rc::new(move || {
            if let Some(this) = weak.upgrade() {
                if let Some(rare) = this.rare.get().filter(|rare| !rare.layout_updated.is_empty()) {
                    for (_, handler) in rare.layout_updated.snapshot().iter() {
                        handler();
                    }
                }
            }
        }));
        rare.layout_updated_subscription.set(Some((manager, token)));
    }

    fn unsubscribe_layout_updated(&self) {
        if let Some((manager, token)) = self.rare.get().and_then(|rare| rare.layout_updated_subscription.take()) {
            manager.remove_layout_updated(token);
        }
    }

    // Inlined into its one caller, the layout manager's viewport pass (pinned: thin LTO stopped
    // inlining it after unrelated changes of the property store).
    #[inline]
    pub(crate) fn raise_effective_viewport_changed(&self, e: &EffectiveViewportChangedEventArgs) {
        if let Some(rare) = self.rare.get().filter(|rare| !rare.effective_viewport_changed.is_empty()) {
            for (_, handler) in rare.effective_viewport_changed.snapshot().iter() {
                handler(e);
            }
        }
    }

    // --- properties -------------------------------------------------------

    /// Executes a layout pass.
    ///
    /// You should not usually need to call this method explicitly: the layout
    /// manager schedules layout passes itself.
    pub fn update_layout(&self) {
        if let Some(manager) = self.get_layout_manager() {
            manager.execute_layout_pass();
        }
    }

    /// The width of the element.
    pub fn width(&self) -> f64 {
        self.hot_constraint(
            LayoutConstraints::WIDTH,
            |c| c.width,
            |c, v| c.width = v,
            || self.get_value(Self::width_property()),
        )
    }

    pub fn set_width(&self, value: f64) {
        self.set_value(Self::width_property(), value)
    }

    /// The height of the element.
    pub fn height(&self) -> f64 {
        self.hot_constraint(
            LayoutConstraints::HEIGHT,
            |c| c.height,
            |c, v| c.height = v,
            || self.get_value(Self::height_property()),
        )
    }

    pub fn set_height(&self, value: f64) {
        self.set_value(Self::height_property(), value)
    }

    /// The minimum width of the element.
    pub fn min_width(&self) -> f64 {
        self.hot_constraint(
            LayoutConstraints::MIN_WIDTH,
            |c| c.min_width,
            |c, v| c.min_width = v,
            || self.get_value(Self::min_width_property()),
        )
    }

    pub fn set_min_width(&self, value: f64) {
        self.set_value(Self::min_width_property(), value)
    }

    /// The maximum width of the element.
    pub fn max_width(&self) -> f64 {
        self.hot_constraint(
            LayoutConstraints::MAX_WIDTH,
            |c| c.max_width,
            |c, v| c.max_width = v,
            || self.get_value(Self::max_width_property()),
        )
    }

    pub fn set_max_width(&self, value: f64) {
        self.set_value(Self::max_width_property(), value)
    }

    /// The minimum height of the element.
    pub fn min_height(&self) -> f64 {
        self.hot_constraint(
            LayoutConstraints::MIN_HEIGHT,
            |c| c.min_height,
            |c, v| c.min_height = v,
            || self.get_value(Self::min_height_property()),
        )
    }

    pub fn set_min_height(&self, value: f64) {
        self.set_value(Self::min_height_property(), value)
    }

    /// The maximum height of the element.
    pub fn max_height(&self) -> f64 {
        self.hot_constraint(
            LayoutConstraints::MAX_HEIGHT,
            |c| c.max_height,
            |c, v| c.max_height = v,
            || self.get_value(Self::max_height_property()),
        )
    }

    pub fn set_max_height(&self, value: f64) {
        self.set_value(Self::max_height_property(), value)
    }

    /// The margin around the element.
    pub fn margin(&self) -> Thickness {
        self.hot_constraint(
            LayoutConstraints::MARGIN,
            |c| c.margin,
            |c, v| c.margin = v,
            || self.get_value(Self::margin_property()),
        )
    }

    pub fn set_margin(&self, value: Thickness) {
        self.set_value(Self::margin_property(), value)
    }

    /// The element's preferred horizontal alignment in its parent.
    pub fn horizontal_alignment(&self) -> HorizontalAlignment {
        self.hot_constraint(
            LayoutConstraints::HORIZONTAL_ALIGNMENT,
            |c| c.horizontal_alignment,
            |c, v| c.horizontal_alignment = v,
            || self.get_value(Self::horizontal_alignment_property()),
        )
    }

    pub fn set_horizontal_alignment(&self, value: HorizontalAlignment) {
        self.set_value(Self::horizontal_alignment_property(), value)
    }

    /// The element's preferred vertical alignment in its parent.
    pub fn vertical_alignment(&self) -> VerticalAlignment {
        self.hot_constraint(
            LayoutConstraints::VERTICAL_ALIGNMENT,
            |c| c.vertical_alignment,
            |c, v| c.vertical_alignment = v,
            || self.get_value(Self::vertical_alignment_property()),
        )
    }

    pub fn set_vertical_alignment(&self, value: VerticalAlignment) {
        self.set_value(Self::vertical_alignment_property(), value)
    }

    /// The size that this element computed during the measure pass of the
    /// layout process.
    #[inline]
    pub fn desired_size(&self) -> Size {
        window_layout_arena::get_desired_size(self.layout_node())
    }

    fn set_desired_size(&self, value: Size) {
        // A layout pass sets this for every child, mostly to what it is: an unchanged size does
        // not read the property, whose accessor may be a call (it depends on the inlining).
        let old = self.desired_size();
        if old == value {
            return;
        }
        let node = self.ensure_layout_node();
        window_layout_arena::set_desired_size(node, value);
        self.raise_direct_property_changed(Self::desired_size_property(), &old, &value);
    }

    /// Whether the control's layout measure is valid.
    #[inline]
    pub fn is_measure_valid(&self) -> bool {
        window_layout_arena::get_flag(self.layout_node(), FLAG_MEASURE_VALID)
    }

    /// Whether the control's layout arrange is valid.
    #[inline]
    pub fn is_arrange_valid(&self) -> bool {
        window_layout_arena::get_flag(self.layout_node(), FLAG_ARRANGE_VALID)
    }

    /// The private setter of `IsMeasureValid`, which nothing of the
    /// framework calls; the benchmarks reach it (`layout::testing`).
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn set_is_measure_valid(&self, value: bool) {
        let node = self.ensure_layout_node();
        window_layout_arena::set_flag(node, FLAG_MEASURE_VALID, value);
    }

    /// The private setter of `IsArrangeValid` (see
    /// [`set_is_measure_valid`](Self::set_is_measure_valid)).
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn set_is_arrange_valid(&self, value: bool) {
        let node = self.ensure_layout_node();
        window_layout_arena::set_flag(node, FLAG_ARRANGE_VALID, value);
    }

    /// Whether the control's layout should be snapped to pixel boundaries.
    pub fn use_layout_rounding(&self) -> bool {
        let property = Self::use_layout_rounding_property();
        // The property inherits: its value changes with the store of an ancestor, which the
        // generation of this store does not tell. While no store holds a value of it the value
        // is the default of the class, which only its metadata changes, and that is kept
        // (section 9.36).
        if property.as_property().holders() != 0 {
            return self.get_value(property);
        }
        self.hot_constraint(
            LayoutConstraints::USE_LAYOUT_ROUNDING,
            |c| c.use_layout_rounding,
            |c, v| c.use_layout_rounding = v,
            || self.get_value(property),
        )
    }

    pub fn set_use_layout_rounding(&self, value: bool) {
        self.set_value(Self::use_layout_rounding_property(), value)
    }

    /// Whether to use WinUI's physical-pixel rounding rules during layout.
    /// This inherited option applies when layout rounding is enabled.
    // Read for every element and three times for every bordered child in every layout pass:
    // inlined, it is the load of one flag until an element of the process sets the option (the
    // accessor of the property and its count of holders cost more than that, per read).
    /// Whether an element of the process has had a value of the WinUI rounding option.
    #[inline]
    pub(crate) fn winui_measure_rounding_in_use() -> bool {
        WINUI_MEASURE_ROUNDING_SET.load(std::sync::atomic::Ordering::Relaxed)
    }

    #[inline]
    pub fn use_winui_measure_rounding(&self) -> bool {
        if !WINUI_MEASURE_ROUNDING_SET.load(std::sync::atomic::Ordering::Relaxed) {
            return false;
        }
        self.use_winui_measure_rounding_held()
    }

    #[cold]
    #[inline(never)]
    fn use_winui_measure_rounding_held(&self) -> bool {
        self.get_value(Self::use_winui_measure_rounding_property())
    }

    pub fn set_use_winui_measure_rounding(&self, value: bool) {
        self.set_value(Self::use_winui_measure_rounding_property(), value)
    }

    /// How the element is queried as a container (`Container.Sizing`), which the measure of
    /// every element asks for.
    pub(crate) fn container_sizing(&self) -> ContainerSizing {
        self.hot_constraint(
            LayoutConstraints::CONTAINER_SIZING,
            |c| c.container_sizing,
            |c, v| c.container_sizing = v,
            || Container::get_sizing(self),
        )
    }

    /// Reads a cached box constraint from `WindowLayoutArena::box_constraints` when stamped at the
    /// current `value_generation`, falling back to `read()` and caching on miss.
    #[inline]
    fn hot_constraint<T: Copy>(
        &self,
        bit: u16,
        extract: impl FnOnce(&LayoutConstraints) -> T,
        write: impl FnOnce(&mut LayoutConstraints, T),
        read: impl FnOnce() -> T,
    ) -> T {
        let node = self.layout_node();
        let generation = self.values().value_generation();
        if let Some(cached) = window_layout_arena::try_read_constraint(node, generation, bit, extract) {
            return cached;
        }
        let value = read();
        if node.is_some() && self.values().value_generation() == generation {
            window_layout_arena::store_constraint(node, generation, bit, |c| write(c, value));
        }
        value
    }

    /// The available size passed in the previous layout pass, if any.
    pub fn previous_measure(&self) -> Option<Size> {
        window_layout_arena::get_previous_measure(self.layout_node())
    }

    /// The rect passed in the previous layout pass, if any.
    pub fn previous_arrange(&self) -> Option<Rect> {
        window_layout_arena::get_previous_arrange(self.layout_node())
    }

    /// Updates `previous_arrange` during `ScrollContentPresenter`'s O(1) compositor offset fast path
    /// so subsequent arrange passes know the child's current rect.
    #[doc(hidden)]
    pub fn set_previous_arrange_for_scroll(&self, rect: Rect) {
        let node = self.ensure_layout_node();
        window_layout_arena::set_previous_arrange(node, Some(rect));
    }

    // --- layout -----------------------------------------------------------

    /// Carries out a measure of the control.
    ///
    /// What most measures of a pass are, an element offered the size it was measured at or one
    /// inside its hold, is the test below and nothing more, where the element is measured from;
    /// the measure itself is out of line (`measure_at`), as the arrangement is. Which of the two
    /// a caller gets is said here and not left to where a build puts its code (section 9.80).
    #[inline]
    pub fn measure(&self, available_size: Size) {
        if window_layout_arena::try_measure_fast_hit(self.layout_node(), available_size) {
            return;
        }
        self.measure_at(available_size);
    }

    /// Measures the element at `available_size`: its measure is invalid, or the size is neither
    /// the one it was measured at nor inside its hold. (A size that is not a number is neither.)
    #[inline(never)]
    fn measure_at(&self, available_size: Size) {
        if available_size.width.is_nan() || available_size.height.is_nan() {
            panic!("Cannot call Measure using a size with NaN values.");
        }

        #[cfg(feature = "ui-profiling")]
        let _profile = crate::diagnostics::ui_profile::layout(
            self,
            crate::diagnostics::ui_profile::Phase::Measure,
        );
        let node = self.ensure_layout_node();
        let previous_desired_size = window_layout_arena::get_desired_size(node);
        window_layout_arena::set_measure_hold(node, None);
        crate::perf_count!(MeasuresExecuted);

        window_layout_arena::set_flag(node, FLAG_MEASURE_VALID, true);
        self.clear_subtree_measure_invalid();

        window_layout_arena::set_flag(node, FLAG_MEASURING, true);
        let guard = MeasuringGuard(self);
        let desired_size = self.measure_core(available_size);
        drop(guard);

        if Self::is_invalid_size(desired_size) {
            panic!("Invalid size returned for Measure.");
        }

        self.set_desired_size(desired_size);
        window_layout_arena::set_previous_measure(self.layout_node(), Some(available_size));

        if self.desired_size() != previous_desired_size {
            if let Some(parent) = self.visual_parent() {
                if let Some(parent) = parent.downcast_ref::<Layoutable>() {
                    parent.child_desired_size_changed(self);
                }
            }
        }
    }

    /// The available sizes over which the last measure of the element holds, if any (section
    /// 9.15 of desktop-performance.md): a panel whose children's constraints follow its own reads
    /// its children's holds to compute its own.
    pub fn measure_hold(&self) -> Option<crate::layout::MeasureHold> {
        let node = self.layout_node();
        if window_layout_arena::get_flag(node, FLAG_MEASURE_VALID) {
            window_layout_arena::get_measure_hold(node)
        } else {
            None
        }
    }

    /// Arranges the control and its children.
    ///
    /// For an element that stays where it is, which most are in a pass, this is the test below
    /// and nothing more, where the element is arranged from; everything else is out of line
    /// (`arrange_at`), as with `measure`. A rectangle that is not one was never the rectangle an
    /// element was arranged at, so it is told there.
    #[inline]
    pub fn arrange(&self, rect: Rect) {
        if window_layout_arena::try_arrange_fast_hit(self.layout_node(), rect) {
            return;
        }
        self.arrange_at(rect);
    }

    /// Arranges the element at `rect`: its measure or its arrangement is invalid, or `rect` is
    /// not the rectangle it was arranged at.
    #[inline(never)]
    fn arrange_at(&self, rect: Rect) {
        if Self::is_invalid_rect(rect) {
            panic!("Invalid Arrange rectangle.");
        }

        if !self.is_measure_valid() {
            self.measure(self.previous_measure().unwrap_or(rect.size()));
        }

        // Measured again, and still where it was.
        if window_layout_arena::try_arrange_fast_hit(self.layout_node(), rect) {
            return;
        }

        #[cfg(feature = "ui-profiling")]
        let _profile = crate::diagnostics::ui_profile::layout(
            self,
            crate::diagnostics::ui_profile::Phase::Arrange,
        );
        let node = self.ensure_layout_node();
        let valid = window_layout_arena::replace_flag(node, FLAG_ARRANGE_VALID, true);
        crate::perf_count!(ArrangesExecuted);
        // See `arrange_moved_only`. An element that is not in a tree has no layout manager that
        // arranges what is invalid below it: the arrangement of its inside is the visit that
        // finds it (a tree measured and arranged by hand). One that was not visible when it was
        // arranged last is invalid: it invalidates itself when it is shown.
        if valid
            && window_layout_arena::get_previous_arrange(node).is_some_and(|previous| previous.size() == rect.size())
            && self.is_attached_to_visual_tree()
        {
            window_layout_arena::set_flag(node, FLAG_ARRANGE_MOVED_ONLY, true);
            self.arrange_core(rect);
            window_layout_arena::set_flag(self.layout_node(), FLAG_ARRANGE_MOVED_ONLY, false);
        } else {
            self.arrange_core(rect);
        }
        window_layout_arena::set_previous_arrange(self.layout_node(), Some(rect));
    }

    /// Clears `subtree_measure_invalid` of this element and of the ancestors that have it: one
    /// of their descendants is measured. The flagged elements are closed downwards (the
    /// descendants of a flagged element are flagged), so the first ancestor without it ends the
    /// walk; in a layout pass that is the parent, measured first.
    fn clear_subtree_measure_invalid(&self) {
        window_layout_arena::set_flag(self.layout_node(), FLAG_SUBTREE_MEASURE_INVALID, false);
        let mut parent = self.get_visual_parent();
        while let Some(visual) = parent {
            if let Some(layoutable) = visual.downcast_ref::<Layoutable>() {
                if !window_layout_arena::replace_flag(
                    layoutable.layout_node(),
                    FLAG_SUBTREE_MEASURE_INVALID,
                    false,
                ) {
                    break;
                }
            }
            parent = visual.get_visual_parent();
        }
    }

    /// Invalidates the measurement of the control and queues a new layout
    /// pass.
    pub fn invalidate_measure(&self) {
        let node = self.layout_node();
        if window_layout_arena::get_flag(node, FLAG_MEASURE_VALID) {
            window_layout_arena::set_flag(node, FLAG_MEASURE_VALID | FLAG_ARRANGE_VALID, false);

            if self.is_attached_to_visual_tree() {
                if let Some(manager) = self.get_layout_manager() {
                    manager.invalidate_measure(self);
                }
                self.invalidate_visual_for_layout();
            }
            self.on_measure_invalidated();
        }
    }

    /// Invalidates the arrangement of the control and queues a new layout
    /// pass.
    pub fn invalidate_arrange(&self) {
        let node = self.layout_node();
        if window_layout_arena::get_flag(node, FLAG_ARRANGE_VALID) {
            window_layout_arena::set_flag(node, FLAG_ARRANGE_VALID, false);
            if let Some(manager) = self.get_layout_manager() {
                manager.invalidate_arrange(self);
            }
            self.invalidate_visual_for_layout();
        }
    }

    /// Called by a child when its desired size changes.
    pub(crate) fn child_desired_size_changed(&self, _control: &Layoutable) {
        if !window_layout_arena::get_flag(self.layout_node(), FLAG_MEASURING) {
            self.invalidate_measure();
        }
    }

    /// Marks a property as affecting the control's measurement: after a
    /// change to any of the properties on an object of class `T`,
    /// `invalidate_measure` is called on it.
    pub fn affects_measure<T: ObjectType + Upcast<Layoutable>>(properties: &[&'static FerroProperty]) {
        for property in properties {
            property
                .changed()
                .add_class_handler::<T>(|sender, _| {
                    let layoutable: &Layoutable = sender.upcast();
                    layoutable.invalidate_measure();
                })
                .detach();
        }
    }

    /// Marks a property as affecting the control's arrangement: after a
    /// change to any of the properties on an object of class `T`,
    /// `invalidate_arrange` is called on it.
    pub fn affects_arrange<T: ObjectType + Upcast<Layoutable>>(properties: &[&'static FerroProperty]) {
        for property in properties {
            property
                .changed()
                .add_class_handler::<T>(|sender, _| {
                    let layoutable: &Layoutable = sender.upcast();
                    layoutable.invalidate_arrange();
                })
                .detach();
        }
    }

    fn ancestor_became_visible(&self, layout_manager: &dyn ILayoutManager) {
        if !self.is_visible() {
            return;
        }

        if !self.is_measure_valid() {
            layout_manager.invalidate_measure(self);
            self.invalidate_visual();
        } else if !self.is_arrange_valid() {
            layout_manager.invalidate_arrange(self);
            self.invalidate_visual();
        }

        if let Some(children) = self.visual_children_snapshot() {
            for child in children.iter() {
                if let Some(child) = child.downcast_ref::<Layoutable>() {
                    child.ancestor_became_visible(layout_manager);
                }
            }
        }
    }

    fn is_invalid_rect(rect: Rect) -> bool {
        MathUtilities::is_negative_or_non_finite(rect.width)
            || MathUtilities::is_negative_or_non_finite(rect.height)
            || !MathUtilities::is_finite(rect.x)
            || !MathUtilities::is_finite(rect.y)
    }

    fn is_invalid_size(size: Size) -> bool {
        MathUtilities::is_negative_or_non_finite(size.width) || MathUtilities::is_negative_or_non_finite(size.height)
    }
}

/// Resets the "measuring" flag even if `measure_core` unwinds or migrates arenas.
struct MeasuringGuard<'a>(&'a Layoutable);

impl Drop for MeasuringGuard<'_> {
    fn drop(&mut self) {
        window_layout_arena::set_flag(self.0.layout_node(), FLAG_MEASURING, false);
    }
}

#[cfg(test)]
#[path = "unchanged_layout_value_tests.rs"]
mod unchanged_layout_value_tests;
