use crate::{ControlImpl, Decorator};
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{LayoutHelper, Layoutable, LayoutableImpl};
use crate::utils::LazyBorderRenderHelper;
use ferroui_base::media::{BackgroundSizing, BoxShadows, DrawingContext, IBrush};
use ferroui_base::property_store::HotValue;
use ferroui_base::utilities::{AbsentCell, MathUtilities, OptionCell};
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_property, instantiate_with, CornerRadius, FerroObjectImpl, FerroObjectImplExt,
    FerroProperty, FerroPropertyChangedEventArgs, Ref, Size, StyledElementImpl, StyledProperty,
    StyledPropertyOptions, Thickness, Visual, VisualImpl,
};
use std::cell::Cell;
use std::rc::Rc;

/// A control which decorates a child with a border and background.
#[repr(C)]
pub struct Border {
    base: Decorator,
    // Not upstream (section 9.107): without the tag of an option, as the sizes of a layoutable.
    layout_thickness: AbsentCell<Thickness>,
    scale: Cell<f64>,
    border_render_helper: LazyBorderRenderHelper,
    // A cell without a borrow flag (section 9.107): set once, and read only to set its corner radius.
    border_visual: OptionCell<crate::border_visual::CompositionBorderVisual>,
    /// Not upstream: the value properties layout and rendering read, kept while the value store
    /// of the border is unchanged (docs/porting/desktop-performance.md, section 9.28).
    kept: HotValue<KeptBorderValues>,
}

/// The properties of a border that are plain values and do not inherit.
#[derive(Clone, Copy, Default)]
struct KeptBorderValues {
    border_thickness: Thickness,
    corner_radius: CornerRadius,
    background_sizing: BackgroundSizing,
    /// Whether the border has something to draw: a background, a border brush or a shadow.
    draws: bool,
}

ferro_class!(Border: Decorator);
ferroui_base::ferro_class_info!(Border { new: Border::new });
ferro_impl_classes!(Border: StyledElementImpl, InteractiveImpl, InputElementImpl, ControlImpl);

impl VisualImpl for Border {
    fn render(this: &Self, context: &mut DrawingContext) {
        this.border_render_helper.render(
            context,
            this.bounds().size(),
            this.layout_thickness(),
            this.corner_radius(),
            this.background_sizing(),
            this.background().as_ref(),
            this.border_brush().as_ref(),
            &this.box_shadow(),
        );
    }

    /// A border draws its background, its border and its shadows, each as large as it is: one
    /// that has none of them draws nothing, at any size (desktop-performance.md, section 9.89).
    fn resize_changes_drawing(this: &Self, _old: ferroui_base::Size, _new: ferroui_base::Size) -> bool {
        // Asked for every new size: the answer is kept with the other values of the border.
        this.kept_values().draws
    }

    // The rounded clip of the immediate renderer (`IVisualWithRoundRectClip`
    // upstream).
    fn clip_to_bounds_radius(this: &Self) -> Option<CornerRadius> {
        Some(this.corner_radius())
    }

    // A border that clips to its bounds clips with its corner radius, which is what its
    // composition visual does: its drawing is not an item of the composition visual above
    // (docs/porting/desktop-performance.md, section 9.42).
    fn requires_composition_visual(this: &Self) -> bool {
        this.clip_to_bounds()
    }

    fn create_composition_visual(
        this: &Self,
        compositor: &Rc<ferroui_base::rendering::composition::Compositor>,
    ) -> ferroui_base::rendering::composition::CompositionDrawListVisual {
        let border_visual = crate::border_visual::CompositionBorderVisual::new(compositor, this);
        border_visual.set_corner_radius(this.corner_radius());
        let result = border_visual.as_draw_list_visual().clone();
        this.border_visual.set(Some(border_visual));
        result
    }
}

ferroui_base::ferro_overrides! { impl FerroObjectImpl for Border {
    // The names the handler below matches. A name added to the handler is added here.
    inherited_reactions: ferroui_base::InheritedReactions::to(|property| {
        matches!(property.name(), "UseLayoutRounding" | "BorderThickness" | "CornerRadius").into()
    })
    .for_every_property();

    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);
        match change.property().name() {
            "UseLayoutRounding" | "BorderThickness" => this.layout_thickness.set(None),
            "CornerRadius" => {
                if this.border_visual.is_some() {
                    let corner_radius = this.corner_radius();
                    this.border_visual.with(|border_visual| {
                        if let Some(border_visual) = border_visual {
                            border_visual.set_corner_radius(corner_radius);
                        }
                    });
                }
            }
            _ => {}
        }
    }
} }

impl LayoutableImpl for Border {
    fn measure_hold_override(this: &Self, _constraint: Size) -> Option<ferroui_base::layout::MeasureHold> {
        let child = this.child();
        LayoutHelper::measure_hold_with_border(
            child.as_deref().map(|c| -> &Layoutable { c }),
            this.padding(),
            this.border_thickness(),
        )
    }

    fn measure_override(this: &Self, available_size: Size) -> Size {
        let child = this.child();
        LayoutHelper::measure_child_with_border(
            child.as_deref().map(|c| -> &Layoutable { c }),
            available_size,
            this.padding(),
            this.border_thickness(),
        )
    }

    fn arrange_override(this: &Self, final_size: Size) -> Size {
        let child = this.child();
        LayoutHelper::arrange_child_with_border(
            child.as_deref().map(|c| -> &Layoutable { c }),
            final_size,
            this.padding(),
            this.border_thickness(),
        )
    }
}

ferroui_base::ferro_properties! { impl Border {
    ferro_property!(
        /// Defines the `Background` property.
        pub fn background_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
            FerroProperty::register::<Border, _>("Background", None)
        }
    );

    ferro_property!(
        /// Defines the `BackgroundSizing` property.
        pub fn background_sizing_property() -> StyledProperty<BackgroundSizing> {
            FerroProperty::register::<Border, _>("BackgroundSizing", BackgroundSizing::CenterBorder)
        }
    );

    ferro_property!(
        /// Defines the `BorderBrush` property.
        pub fn border_brush_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
            FerroProperty::register::<Border, _>("BorderBrush", None)
        }
    );

    ferro_property!(
        /// Defines the `BorderThickness` property.
        pub fn border_thickness_property() -> StyledProperty<Thickness> {
            FerroProperty::register_with::<Border, _>(
                "BorderThickness",
                StyledPropertyOptions::new(Thickness::default())
                    .validate(|value| Layoutable::margin_property().validate_value().is_none_or(|validate| validate(value))),
            )
        }
    );

    ferro_property!(
        /// Defines the `CornerRadius` property.
        pub fn corner_radius_property() -> StyledProperty<CornerRadius> {
            FerroProperty::register::<Border, _>("CornerRadius", CornerRadius::default())
        }
    );

    ferro_property!(
        /// Defines the `BoxShadow` property.
        pub fn box_shadow_property() -> StyledProperty<BoxShadows> {
            FerroProperty::register::<Border, _>("BoxShadow", BoxShadows::default())
        }
    );
} }

impl Border {
    fn static_constructor() {
        Visual::affects_render::<Border>(&[
            Self::background_property().as_property(),
            Self::background_sizing_property().as_property(),
            Self::border_brush_property().as_property(),
            Self::border_thickness_property().as_property(),
            Self::corner_radius_property().as_property(),
            Self::box_shadow_property().as_property(),
        ]);
        Layoutable::affects_measure::<Border>(&[Self::border_thickness_property().as_property()]);
    }

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    pub fn construct() -> Self {
        Self {
            base: Decorator::construct(),
            layout_thickness: AbsentCell::new(),
            scale: Cell::new(0.0),
            border_render_helper: LazyBorderRenderHelper::default(),
            border_visual: OptionCell::new(),
            kept: HotValue::default(),
        }
    }

    pub fn new() -> Ref<Self> {
        instantiate_with(Self::construct)
    }

    #[inline]
    fn kept_values(&self) -> KeptBorderValues {
        self.kept.get_for(self, || self.read_kept_values())
    }

    /// The values `kept_values` keeps, read from the value store. Not part of the readers: they
    /// are asked on every measure, arrange and new size, and find the kept values there.
    #[cold]
    #[inline(never)]
    fn read_kept_values(&self) -> KeptBorderValues {
        KeptBorderValues {
            border_thickness: self.get_value(Self::border_thickness_property()),
            corner_radius: self.get_value(Self::corner_radius_property()),
            background_sizing: self.get_value(Self::background_sizing_property()),
            draws: self.with_value(Self::background_property(), Option::is_some)
                || self.with_value(Self::border_brush_property(), Option::is_some)
                || self.with_value(Self::box_shadow_property(), |shadows| shadows.count() > 0),
        }
    }

    /// A brush with which to paint the background.
    pub fn background(&self) -> Option<Rc<dyn IBrush>> {
        self.get_value(Self::background_property())
    }

    pub fn set_background(&self, value: Option<Rc<dyn IBrush>>) {
        self.set_value(Self::background_property(), value)
    }

    /// Whether a render of the border made its renderer.
    #[cfg(test)]
    pub(crate) fn has_border_renderer(&self) -> bool {
        self.border_render_helper.is_made()
    }

    /// How the background is drawn relative to the border.
    pub fn background_sizing(&self) -> BackgroundSizing {
        self.kept_values().background_sizing
    }

    pub fn set_background_sizing(&self, value: BackgroundSizing) {
        self.set_value(Self::background_sizing_property(), value)
    }

    /// A brush with which to paint the border.
    pub fn border_brush(&self) -> Option<Rc<dyn IBrush>> {
        self.get_value(Self::border_brush_property())
    }

    pub fn set_border_brush(&self, value: Option<Rc<dyn IBrush>>) {
        self.set_value(Self::border_brush_property(), value)
    }

    /// The thickness of the border.
    pub fn border_thickness(&self) -> Thickness {
        self.kept_values().border_thickness
    }

    pub fn set_border_thickness(&self, value: Thickness) {
        self.set_value(Self::border_thickness_property(), value)
    }

    /// The radius of the border rounded corners.
    pub fn corner_radius(&self) -> CornerRadius {
        self.kept_values().corner_radius
    }

    pub fn set_corner_radius(&self, value: CornerRadius) {
        self.set_value(Self::corner_radius_property(), value)
    }

    /// The box shadow effect parameters.
    pub fn box_shadow(&self) -> BoxShadows {
        self.get_value(Self::box_shadow_property())
    }

    pub fn set_box_shadow(&self, value: BoxShadows) {
        self.set_value(Self::box_shadow_property(), value)
    }

    /// The border thickness used for rendering: rounded to device pixels
    /// when layout rounding is in use.
    pub fn layout_thickness(&self) -> Thickness {
        self.verify_scale();

        match self.layout_thickness.get() {
            Some(thickness) => thickness,
            None => {
                let mut border_thickness = self.border_thickness();

                if self.use_layout_rounding() {
                    border_thickness = LayoutHelper::round_layout_thickness(border_thickness, self.scale.get());
                }

                self.layout_thickness.set(Some(border_thickness));
                border_thickness
            }
        }
    }

    fn verify_scale(&self) {
        let current_scale = LayoutHelper::get_layout_scale(self);
        if MathUtilities::are_close(current_scale, self.scale.get()) {
            return;
        }

        self.scale.set(current_scale);
        self.layout_thickness.set(None);
    }

    /// The corner radius with which the visual is clipped when it clips to
    /// its bounds.
    pub fn clip_to_bounds_radius(&self) -> CornerRadius {
        self.corner_radius()
    }
}
