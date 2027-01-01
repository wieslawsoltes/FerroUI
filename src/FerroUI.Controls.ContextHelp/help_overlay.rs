//! `HelpOverlay`: places a help card beside the control it explains, puts a spotlight on the
//! visible part of that control and dims the rest of the overlay.

use crate::{HelpAnchorVisibility, HelpCalloutLayout, HelpCalloutOptions, HelpCard, HelpPlacementMode};
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::IBrush;
use ferroui_base::reactive::Subscription;
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_properties, ferro_property, instantiate, CornerRadius, DirectProperty,
    FerroObjectImpl, FerroObjectImplExt, FerroProperty, FerroPropertyChangedEventArgs, Nullable, Rect, Ref, Size,
    StyledElementImpl, StyledProperty, Thickness, VisualImpl,
};
use ferroui_controls::{Border, Control, ControlImpl};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The number of dim rectangles around a spotlight: above, below, left and right of it.
const DIM_PARTS: usize = 4;

/// Shows a help card ([`child`](Self::child), usually a [`HelpCard`]) next to the control it
/// explains, in the host's overlay layer.
///
/// The overlay fills the space it is given; that space is the viewport of the placement
/// ([`HelpCalloutLayout::compute`]). The target is [`target`](Self::target), a control whose
/// bounds the overlay follows through layout changes and scrolling, or else
/// [`target_bounds`](Self::target_bounds), a rectangle in the coordinates of the overlay that the
/// host keeps current (clipped against its scroll containers). Without either the card is centered
/// and nothing is lit.
///
/// The dimmed area and the spotlight let pointer input through to the controls below unless
/// [`is_blocking_outside`](Self::is_blocking_outside) is set; the overlay never dismisses itself or
/// triggers the control it explains. A [`HelpCard`] child gets the visibility of the target and
/// whether it overlaps it, for its notice.
#[repr(C)]
pub struct HelpOverlay {
    base: Control,
    dims: Vec<Ref<Border>>,
    spotlight: Ref<Border>,
    layout: RefCell<Option<HelpCalloutLayout>>,
    anchor_visibility: Cell<HelpAnchorVisibility>,
    overlaps_target: Cell<bool>,
    actual_placement: Cell<HelpPlacementMode>,
    is_compact: Cell<bool>,
    /// The target bounds of the last arrange, to notice that a followed target moved.
    arranged_target: Cell<Option<Rect>>,
    target_layout: RefCell<Option<Subscription>>,
}

ferro_class!(HelpOverlay: Control);
ferroui_base::ferro_class_info!(HelpOverlay {
    new: HelpOverlay::new,
    markup: {
        namespace: "FerroUI.Controls",
        content: Child,
    },
});
ferro_impl_classes!(HelpOverlay: StyledElementImpl, VisualImpl, InteractiveImpl, InputElementImpl, ControlImpl);

#[ferroui_base::ferro_override]
impl FerroObjectImpl for HelpOverlay {
    fn constructed(this: &Self) {
        Self::parent_constructed(this);
        for dim in &this.dims {
            dim.classes().add("help-dim");
            this.visual_children().add(dim.clone().upcast());
        }
        this.spotlight.classes().add("help-spotlight");
        this.spotlight.set_is_hit_test_visible(false);
        this.visual_children().add(this.spotlight.clone().upcast());
        this.update_parts();
    }

    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);
        let property = change.property();
        if property == Self::child_property().as_property() {
            let (old_child, new_child) = change.get_old_and_new_value::<Option<Ref<Control>>>();
            if let Some(old_child) = old_child {
                old_child.set_parent(None);
                this.logical_children().remove(&old_child.clone().upcast());
                this.visual_children().remove(&old_child.upcast());
            }
            if let Some(new_child) = new_child {
                new_child.set_parent(this.to_ref());
                this.logical_children().add(new_child.clone().upcast());
                this.visual_children().add(new_child.upcast());
            }
            this.invalidate_measure();
        } else if property == Self::target_property().as_property() {
            this.follow_target();
            this.invalidate_arrange();
        } else if property == Self::dim_brush_property().as_property()
            || property == Self::spotlight_brush_property().as_property()
            || property == Self::spotlight_thickness_property().as_property()
            || property == Self::spotlight_corner_radius_property().as_property()
            || property == Self::is_blocking_outside_property().as_property()
        {
            this.update_parts();
        } else if property == Self::target_bounds_property().as_property()
            || property == Self::preferred_placement_property().as_property()
            || property == Self::viewport_margin_property().as_property()
            || property == Self::target_gap_property().as_property()
            || property == Self::spotlight_padding_property().as_property()
            || property == Self::min_card_width_property().as_property()
            || property == Self::min_card_height_property().as_property()
        {
            this.invalidate_arrange();
        } else if property == Self::card_width_property().as_property()
            || property == Self::card_height_property().as_property()
        {
            this.invalidate_measure();
        }
    }
}

#[ferroui_base::ferro_override]
impl LayoutableImpl for HelpOverlay {
    fn measure_override(this: &Self, available_size: Size) -> Size {
        let card = Size::new(this.card_width().max(0.0), this.card_height().max(0.0));
        for dim in &this.dims {
            dim.measure(Size::new(0.0, 0.0));
        }
        this.spotlight.measure(Size::new(0.0, 0.0));
        if let Some(child) = this.child() {
            child.measure(Size::new(card.width.min(available_size.width), card.height.min(available_size.height)));
        }
        // The overlay covers the space of its host; without a finite size it takes the card's.
        Size::new(
            if available_size.width.is_finite() { available_size.width } else { card.width },
            if available_size.height.is_finite() { available_size.height } else { card.height },
        )
    }

    fn arrange_override(this: &Self, final_size: Size) -> Size {
        let target = this.current_target_bounds();
        this.arranged_target.set(target);
        let layout = HelpCalloutLayout::compute(
            Rect::new(0.0, 0.0, final_size.width, final_size.height),
            target,
            Size::new(this.card_width(), this.card_height()),
            this.callout_options(),
        );
        for (index, dim) in this.dims.iter().enumerate() {
            dim.arrange(layout.dimming.get(index).copied().unwrap_or_default());
        }
        this.spotlight.arrange(layout.spotlight.unwrap_or_default());
        if let Some(child) = this.child() {
            child.arrange(layout.callout);
            if let Some(card) = child.cast::<HelpCard>() {
                card.set_anchor_visibility(layout.anchor_visibility);
                card.set_overlaps_target(layout.overlaps_target);
            }
        }
        this.set_and_raise_cell(Self::anchor_visibility_property(), &this.anchor_visibility, layout.anchor_visibility);
        this.set_and_raise_cell(Self::overlaps_target_property(), &this.overlaps_target, layout.overlaps_target);
        this.set_and_raise_cell(Self::actual_placement_property(), &this.actual_placement, layout.placement);
        this.set_and_raise_cell(Self::is_compact_property(), &this.is_compact, layout.compact);
        *this.layout.borrow_mut() = Some(layout);
        final_size
    }
}

ferro_properties! { impl HelpOverlay, also [
    HelpOverlay::anchor_visibility_property,
    HelpOverlay::overlaps_target_property,
    HelpOverlay::actual_placement_property,
    HelpOverlay::is_compact_property,
] {
        /// Defines the `Child` property.
        pub fn child_property() -> StyledProperty<Option<Ref<Control>>> {
            FerroProperty::register::<HelpOverlay, _>("Child", None)
        }

        /// Defines the `Target` property.
        pub fn target_property() -> StyledProperty<Option<Ref<Control>>> {
            FerroProperty::register::<HelpOverlay, _>("Target", None)
        }

        /// Defines the `TargetBounds` property.
        pub fn target_bounds_property() -> StyledProperty<Option<Rect>> {
            FerroProperty::register::<HelpOverlay, _>("TargetBounds", None)
        }

        /// Defines the `PreferredPlacement` property.
        pub fn preferred_placement_property() -> StyledProperty<HelpPlacementMode> {
            FerroProperty::register::<HelpOverlay, _>("PreferredPlacement", HelpPlacementMode::Auto)
        }

        /// Defines the `CardWidth` property.
        pub fn card_width_property() -> StyledProperty<f64> {
            FerroProperty::register::<HelpOverlay, _>("CardWidth", 360.0)
        }

        /// Defines the `CardHeight` property.
        pub fn card_height_property() -> StyledProperty<f64> {
            FerroProperty::register::<HelpOverlay, _>("CardHeight", 420.0)
        }

        /// Defines the `MinCardWidth` property.
        pub fn min_card_width_property() -> StyledProperty<f64> {
            FerroProperty::register::<HelpOverlay, _>("MinCardWidth", 240.0)
        }

        /// Defines the `MinCardHeight` property.
        pub fn min_card_height_property() -> StyledProperty<f64> {
            FerroProperty::register::<HelpOverlay, _>("MinCardHeight", 220.0)
        }

        /// Defines the `ViewportMargin` property.
        pub fn viewport_margin_property() -> StyledProperty<f64> {
            FerroProperty::register::<HelpOverlay, _>("ViewportMargin", 8.0)
        }

        /// Defines the `TargetGap` property.
        pub fn target_gap_property() -> StyledProperty<f64> {
            FerroProperty::register::<HelpOverlay, _>("TargetGap", 12.0)
        }

        /// Defines the `SpotlightPadding` property.
        pub fn spotlight_padding_property() -> StyledProperty<f64> {
            FerroProperty::register::<HelpOverlay, _>("SpotlightPadding", 4.0)
        }

        /// Defines the `IsBlockingOutside` property.
        pub fn is_blocking_outside_property() -> StyledProperty<bool> {
            FerroProperty::register::<HelpOverlay, _>("IsBlockingOutside", false)
        }

        /// Defines the `DimBrush` property.
        pub fn dim_brush_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
            FerroProperty::register::<HelpOverlay, _>("DimBrush", None)
        }

        /// Defines the `SpotlightBrush` property.
        pub fn spotlight_brush_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
            FerroProperty::register::<HelpOverlay, _>("SpotlightBrush", None)
        }

        /// Defines the `SpotlightThickness` property.
        pub fn spotlight_thickness_property() -> StyledProperty<f64> {
            FerroProperty::register::<HelpOverlay, _>("SpotlightThickness", 2.0)
        }

        /// Defines the `SpotlightCornerRadius` property.
        pub fn spotlight_corner_radius_property() -> StyledProperty<CornerRadius> {
            FerroProperty::register::<HelpOverlay, _>("SpotlightCornerRadius", CornerRadius::uniform(6.0))
        }
    }
}

impl HelpOverlay {
    ferro_property!(for HelpOverlay;
        /// Defines the read-only `AnchorVisibility` property.
        pub fn anchor_visibility_property() -> DirectProperty<HelpOverlay, HelpAnchorVisibility> {
            FerroProperty::register_direct::<HelpOverlay, HelpAnchorVisibility>(
                "AnchorVisibility",
                |o| o.anchor_visibility(),
                None,
                HelpAnchorVisibility::Missing,
            )
        }
    );

    ferro_property!(for HelpOverlay;
        /// Defines the read-only `OverlapsTarget` property.
        pub fn overlaps_target_property() -> DirectProperty<HelpOverlay, bool> {
            FerroProperty::register_direct::<HelpOverlay, bool>("OverlapsTarget", |o| o.overlaps_target(), None, false)
        }
    );

    ferro_property!(for HelpOverlay;
        /// Defines the read-only `ActualPlacement` property.
        pub fn actual_placement_property() -> DirectProperty<HelpOverlay, HelpPlacementMode> {
            FerroProperty::register_direct::<HelpOverlay, HelpPlacementMode>(
                "ActualPlacement",
                |o| o.actual_placement(),
                None,
                HelpPlacementMode::Center,
            )
        }
    );

    ferro_property!(for HelpOverlay;
        /// Defines the read-only `IsCompact` property.
        pub fn is_compact_property() -> DirectProperty<HelpOverlay, bool> {
            FerroProperty::register_direct::<HelpOverlay, bool>("IsCompact", |o| o.is_compact(), None, false)
        }
    );

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            dims: (0..DIM_PARTS).map(|_| Border::new()).collect(),
            spotlight: Border::new(),
            layout: RefCell::new(None),
            anchor_visibility: Cell::new(HelpAnchorVisibility::Missing),
            overlaps_target: Cell::new(false),
            actual_placement: Cell::new(HelpPlacementMode::Center),
            is_compact: Cell::new(false),
            arranged_target: Cell::new(None),
            target_layout: RefCell::new(None),
        }
    }

    /// Creates an overlay without a card or a target.
    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// The card the overlay places.
    pub fn child(&self) -> Option<Ref<Control>> {
        self.get_value(Self::child_property())
    }

    pub fn set_child(&self, value: impl Into<Nullable<Control>>) {
        self.set_value(Self::child_property(), value.into().0);
    }

    /// The control the help explains. The overlay follows its bounds; it must be in the same
    /// visual tree as the overlay.
    pub fn target(&self) -> Option<Ref<Control>> {
        self.get_value(Self::target_property())
    }

    pub fn set_target(&self, value: impl Into<Nullable<Control>>) {
        self.set_value(Self::target_property(), value.into().0);
    }

    /// The bounds of the explained control in the coordinates of the overlay, used without a
    /// [`target`](Self::target). The host clips them against its scroll containers first.
    pub fn target_bounds(&self) -> Option<Rect> {
        self.get_value(Self::target_bounds_property())
    }

    pub fn set_target_bounds(&self, value: Option<Rect>) {
        self.set_value(Self::target_bounds_property(), value);
    }

    /// The side of the target the card goes to first.
    pub fn preferred_placement(&self) -> HelpPlacementMode {
        self.get_value(Self::preferred_placement_property())
    }

    pub fn set_preferred_placement(&self, value: HelpPlacementMode) {
        self.set_value(Self::preferred_placement_property(), value);
    }

    /// The width of the card when there is room for it.
    pub fn card_width(&self) -> f64 {
        self.get_value(Self::card_width_property())
    }

    pub fn set_card_width(&self, value: f64) {
        self.set_value(Self::card_width_property(), value);
    }

    /// The height of the card when there is room for it.
    pub fn card_height(&self) -> f64 {
        self.get_value(Self::card_height_property())
    }

    pub fn set_card_height(&self, value: f64) {
        self.set_value(Self::card_height_property(), value);
    }

    /// The smallest readable card width: a side narrower than this is not used.
    pub fn min_card_width(&self) -> f64 {
        self.get_value(Self::min_card_width_property())
    }

    pub fn set_min_card_width(&self, value: f64) {
        self.set_value(Self::min_card_width_property(), value);
    }

    /// The smallest readable card height: a side lower than this is not used.
    pub fn min_card_height(&self) -> f64 {
        self.get_value(Self::min_card_height_property())
    }

    pub fn set_min_card_height(&self, value: f64) {
        self.set_value(Self::min_card_height_property(), value);
    }

    /// The distance the card keeps from the edges of the overlay.
    pub fn viewport_margin(&self) -> f64 {
        self.get_value(Self::viewport_margin_property())
    }

    pub fn set_viewport_margin(&self, value: f64) {
        self.set_value(Self::viewport_margin_property(), value);
    }

    /// The distance between the spotlight and the card.
    pub fn target_gap(&self) -> f64 {
        self.get_value(Self::target_gap_property())
    }

    pub fn set_target_gap(&self, value: f64) {
        self.set_value(Self::target_gap_property(), value);
    }

    /// How far the spotlight extends around the visible part of the target.
    pub fn spotlight_padding(&self) -> f64 {
        self.get_value(Self::spotlight_padding_property())
    }

    pub fn set_spotlight_padding(&self, value: f64) {
        self.set_value(Self::spotlight_padding_property(), value);
    }

    /// Whether the dimmed area takes pointer input (without dismissing anything). By default it
    /// lets input through, so the explained control keeps working.
    pub fn is_blocking_outside(&self) -> bool {
        self.get_value(Self::is_blocking_outside_property())
    }

    pub fn set_is_blocking_outside(&self, value: bool) {
        self.set_value(Self::is_blocking_outside_property(), value);
    }

    /// The brush of the dimmed area; the control themes set it.
    pub fn dim_brush(&self) -> Option<Rc<dyn IBrush>> {
        self.get_value(Self::dim_brush_property())
    }

    pub fn set_dim_brush(&self, value: Option<Rc<dyn IBrush>>) {
        self.set_value(Self::dim_brush_property(), value);
    }

    /// The brush of the ring of the spotlight; the control themes set it.
    pub fn spotlight_brush(&self) -> Option<Rc<dyn IBrush>> {
        self.get_value(Self::spotlight_brush_property())
    }

    pub fn set_spotlight_brush(&self, value: Option<Rc<dyn IBrush>>) {
        self.set_value(Self::spotlight_brush_property(), value);
    }

    /// The thickness of the ring of the spotlight.
    pub fn spotlight_thickness(&self) -> f64 {
        self.get_value(Self::spotlight_thickness_property())
    }

    pub fn set_spotlight_thickness(&self, value: f64) {
        self.set_value(Self::spotlight_thickness_property(), value);
    }

    /// The corner radius of the ring of the spotlight.
    pub fn spotlight_corner_radius(&self) -> CornerRadius {
        self.get_value(Self::spotlight_corner_radius_property())
    }

    pub fn set_spotlight_corner_radius(&self, value: CornerRadius) {
        self.set_value(Self::spotlight_corner_radius_property(), value);
    }

    /// How much of the target was visible at the last layout.
    pub fn anchor_visibility(&self) -> HelpAnchorVisibility {
        self.anchor_visibility.get()
    }

    /// Whether the card covered part of the target at the last layout: the viewport was too small
    /// for both.
    pub fn overlaps_target(&self) -> bool {
        self.overlaps_target.get()
    }

    /// The side the card was placed on at the last layout.
    pub fn actual_placement(&self) -> HelpPlacementMode {
        self.actual_placement.get()
    }

    /// Whether the card was smaller than a full card at the last layout.
    pub fn is_compact(&self) -> bool {
        self.is_compact.get()
    }

    /// The layout of the last arrange.
    pub fn callout_layout(&self) -> Option<HelpCalloutLayout> {
        self.layout.borrow().clone()
    }

    fn callout_options(&self) -> HelpCalloutOptions {
        HelpCalloutOptions {
            preferred: self.preferred_placement(),
            margin: self.viewport_margin(),
            gap: self.target_gap(),
            spotlight_padding: self.spotlight_padding(),
            min_card_width: self.min_card_width(),
            min_card_height: self.min_card_height(),
        }
    }

    /// The bounds of the target in the coordinates of the overlay: of [`target`](Self::target)
    /// while it is in the same visual tree, else [`target_bounds`](Self::target_bounds).
    fn current_target_bounds(&self) -> Option<Rect> {
        match self.target() {
            Some(target) => {
                if !target.is_visible() || !target.is_attached_to_visual_tree() {
                    return None;
                }
                let size = target.bounds();
                let transform = target.transform_to_visual(self)?;
                Some(Rect::new(0.0, 0.0, size.width, size.height).transform_to_aabb(transform))
            }
            None => self.target_bounds(),
        }
    }

    /// Follows the layout of the target: a pass that moved it arranges the overlay again.
    fn follow_target(&self) {
        if let Some(subscription) = self.target_layout.borrow_mut().take() {
            subscription.dispose();
        }
        let Some(target) = self.target() else { return };
        let weak = self.to_ref().downgrade();
        let subscription = target.layout_updated(move || {
            if let Some(this) = weak.upgrade() {
                if this.current_target_bounds() != this.arranged_target.get() {
                    this.invalidate_arrange();
                }
            }
        });
        *self.target_layout.borrow_mut() = Some(subscription);
    }

    fn update_parts(&self) {
        let blocking = self.is_blocking_outside();
        let dim = self.dim_brush();
        for part in &self.dims {
            part.set_background(dim.clone());
            part.set_is_hit_test_visible(blocking);
        }
        self.spotlight.set_border_brush(self.spotlight_brush());
        self.spotlight.set_border_thickness(Thickness::uniform(self.spotlight_thickness().max(0.0)));
        self.spotlight.set_corner_radius(self.spotlight_corner_radius());
    }
}
