use crate::utils::debug_display::{append_optional_boxed_value, build_base_debug_display};
use super::as_content_presenter_host;
use crate::documents::TextElement;
use crate::metadata::PseudoClassesAttribute;
use crate::templates::{select_data_template, FuncDataTemplate, IDataTemplate, IDataTemplateSelector};
use crate::{Border, ContentControl, Control, ControlImpl, Decorator, TextBlock};
use ferroui_base::collections::FerroList;
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{HorizontalAlignment, LayoutHelper, Layoutable, LayoutableImpl, VerticalAlignment};
use ferroui_base::logical_tree::LogicalTreeAttachmentEventArgs;
use crate::utils::LazyBorderRenderHelper;
use ferroui_base::media::{
    BackgroundSizing, BoxShadows, DrawingContext, FontFamily, FontStretch, FontStyle, FontWeight, IBrush,
    TextAlignment, TextTrimming, TextWrapping,
};
use ferroui_base::utilities::{MathUtilities, OptionCell};
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_property, instantiate, BoxedValue, CornerRadius, DirectProperty,
    FerroObject, FerroObjectImpl, FerroObjectImplExt, FerroProperty, FerroPropertyChangedEventArgs, Point, Rect, Ref,
    Size, StyledElement, StyledElementImpl, StyledElementImplExt, StyledProperty, Thickness, Vector, Visual,
    VisualImpl, VisualImplExt, WeakRef,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

ferroui_base::ferro_thread_local! {
    static REATTACHING_RECYCLED_CONTAINER: Cell<usize> = const { Cell::new(0) };
    static CLEARING_RECYCLED_CONTAINER: Cell<usize> = const { Cell::new(0) };
}

/// Presents a single item of data inside a templated control.
#[repr(C)]
pub struct ContentPresenter {
    base: Control,
    child: RefCell<Option<Ref<Control>>>,
    created_child: Cell<bool>,
    recycling_data_template: OptionCell<Box<(Rc<dyn IDataTemplate>, Option<Ref<Control>>)>>,
    /// The data context to use for the next child update instead of the one
    /// derived from the content, when set.
    override_data_context: OptionCell<Option<BoxedValue>>,
    // Not upstream (section 9.107): without the tag of an option, as the sizes of a layoutable.
    layout_thickness: ferroui_base::utilities::AbsentCell<Thickness>,
    scale: Cell<f64>,
    host: OptionCell<WeakRef<FerroObject>>,
    border_renderer: LazyBorderRenderHelper,
}

impl ContentPresenter {
    #[doc(hidden)]
    pub const __KIND: u16 = ferroui_base::type_kinds::CONTENT_PRESENTER;
}

ferro_class!(ContentPresenter: Control);
ferroui_base::ferro_class_info!(ContentPresenter { new: ContentPresenter::new });
ferro_impl_classes!(ContentPresenter: InteractiveImpl, InputElementImpl, ControlImpl);

#[ferroui_base::ferro_override]
impl VisualImpl for ContentPresenter {
    fn clip_to_bounds_radius(this: &Self) -> Option<CornerRadius> {
        Some(this.corner_radius())
    }

    fn create_composition_visual(
        this: &Self,
        compositor: &Rc<ferroui_base::rendering::composition::Compositor>,
    ) -> ferroui_base::rendering::composition::CompositionDrawListVisual {
        crate::border_visual::CompositionBorderVisual::new(compositor, this).as_draw_list_visual().clone()
    }

    /// The composition visual cuts with the corners of the moment, whatever it was made for and whenever the presenter got them, as an item of another
    /// one does. A corner radius asks for no composition visual: one that a presenter gets for something else has the radius from here.
    fn synchronize_composition_properties(this: &Self) {
        Self::parent_synchronize_composition_properties(this);
        if let Some(visual) = this.own_composition_visual() {
            let corners = if visual.clip_to_bounds() { this.corner_radius() } else { CornerRadius::default() };
            crate::border_visual::CompositionBorderVisual::set_corner_radius_of(&visual, corners);
        }
    }

    #[optimize(speed)]
    fn render(this: &Self, context: &mut DrawingContext) {
        this.border_renderer.render(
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

    /// As a border: without a background, a border and shadows it draws nothing, at any size
    /// (desktop-performance.md, section 9.89).
    fn resize_changes_drawing(this: &Self, _old: ferroui_base::Size, _new: ferroui_base::Size) -> bool {
        // Asked for every new size: the values are looked at where they are, not taken.
        this.with_value(Self::background_property(), Option::is_some)
            || this.with_value(Self::border_brush_property(), Option::is_some)
            || this.with_value(Self::box_shadow_property(), |shadows| shadows.count() > 0)
    }
}

ferroui_base::ferro_overrides! { impl FerroObjectImpl for ContentPresenter {
    // What the handler below compares with. A name added to the handler is added here.
    inherited_reactions: ferroui_base::InheritedReactions::LAYOUT_ROUNDING;
    binding_reactions: |property| {
        matches!(
            property.name(),
            "Content" | "ContentTemplate" | "ContentTemplateSelector" | "TemplatedParent" | "UseLayoutRounding"
                | "BorderThickness"
        )
        .into()
    };

    fn constructed(this: &Self) {
        Self::parent_constructed(this);
        this.update_pseudo_classes();
    }

    #[optimize(speed)]
    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);
        match change.property().name() {
            "Content" | "ContentTemplate" | "ContentTemplateSelector" => this.content_changed(change),
            "TemplatedParent" => this.templated_parent_changed(change),
            "UseLayoutRounding" | "BorderThickness" => this.layout_thickness.set(None),
            _ => {}
        }
    }
} }

ferroui_base::ferro_overrides! { impl StyledElementImpl for ContentPresenter {
    #[optimize(speed)]
    fn on_attached_to_logical_tree(this: &Self, e: &LogicalTreeAttachmentEventArgs) {
        Self::parent_on_attached_to_logical_tree(this, e);
        if !Self::is_reattaching_recycled_container() {
            this.recycling_data_template.set(None);
        }
        this.created_child.set(false);
        this.invalidate_measure();
    }
} }

#[ferroui_base::ferro_override]
impl LayoutableImpl for ContentPresenter {
    #[optimize(speed)]
    fn apply_template(this: &Self) {
        if !this.created_child.get() && this.is_attached_to_logical_tree() {
            this.update_child();
        }
    }

    #[optimize(speed)]
    fn measure_override(this: &Self, available_size: Size) -> Size {
        let child = this.child();
        LayoutHelper::measure_child_with_border(
            child.as_deref().map(|c| -> &Layoutable { c }),
            available_size,
            this.padding(),
            this.border_thickness(),
        )
    }

    #[optimize(speed)]
    fn arrange_override(this: &Self, final_size: Size) -> Size {
        this.arrange_override_impl(final_size, Vector::default())
    }
}

impl ContentPresenter {
    /// The pseudoclasses set by the class.
    pub const PSEUDO_CLASSES: PseudoClassesAttribute = PseudoClassesAttribute::new(&[":empty"]);
}

ferroui_base::ferro_properties! { impl ContentPresenter, also [ContentPresenter::register_text_scale_factor_enabled, ContentPresenter::__register_properties_after_text_scale_factor_enabled] {
    ferro_property!(
        /// Defines the `Background` property.
        pub fn background_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
            Border::background_property().add_owner::<ContentPresenter>()
        }
    );

    ferro_property!(
        /// Defines the `BackgroundSizing` property.
        pub fn background_sizing_property() -> StyledProperty<BackgroundSizing> {
            Border::background_sizing_property().add_owner::<ContentPresenter>()
        }
    );

    ferro_property!(
        /// Defines the `BorderBrush` property.
        pub fn border_brush_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
            Border::border_brush_property().add_owner::<ContentPresenter>()
        }
    );

    ferro_property!(
        /// Defines the `BorderThickness` property.
        pub fn border_thickness_property() -> StyledProperty<Thickness> {
            Border::border_thickness_property().add_owner::<ContentPresenter>()
        }
    );

    ferro_property!(
        /// Defines the `CornerRadius` property.
        pub fn corner_radius_property() -> StyledProperty<CornerRadius> {
            Border::corner_radius_property().add_owner::<ContentPresenter>()
        }
    );

    ferro_property!(
        /// Defines the `BoxShadow` property.
        pub fn box_shadow_property() -> StyledProperty<BoxShadows> {
            Border::box_shadow_property().add_owner::<ContentPresenter>()
        }
    );

    ferro_property!(
        /// Defines the `Foreground` property.
        pub fn foreground_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
            TextElement::foreground_property().add_owner::<ContentPresenter>()
        }
    );

    ferro_property!(
        /// Defines the `FontFamily` property.
        pub fn font_family_property() -> StyledProperty<FontFamily> {
            TextElement::font_family_property().add_owner::<ContentPresenter>()
        }
    );

    ferro_property!(
        /// Defines the `FontSize` property.
        pub fn font_size_property() -> StyledProperty<f64> {
            TextElement::font_size_property().add_owner::<ContentPresenter>()
        }
    );

    ferro_property!(
        /// Defines the `FontStyle` property.
        pub fn font_style_property() -> StyledProperty<FontStyle> {
            TextElement::font_style_property().add_owner::<ContentPresenter>()
        }
    );

    ferro_property!(
        /// Defines the `FontWeight` property.
        pub fn font_weight_property() -> StyledProperty<FontWeight> {
            TextElement::font_weight_property().add_owner::<ContentPresenter>()
        }
    );

    ferro_property!(
        /// Defines the `FontStretch` property.
        pub fn font_stretch_property() -> StyledProperty<FontStretch> {
            TextElement::font_stretch_property().add_owner::<ContentPresenter>()
        }
    );

    ferro_property!(
        /// Defines the `TextAlignment` property.
        pub fn text_alignment_property() -> StyledProperty<TextAlignment> {
            TextBlock::text_alignment_property().add_owner::<ContentPresenter>()
        }
    );

    ferro_property!(
        /// Defines the `TextWrapping` property.
        pub fn text_wrapping_property() -> StyledProperty<TextWrapping> {
            TextBlock::text_wrapping_property().add_owner::<ContentPresenter>()
        }
    );

    ferro_property!(
        /// Defines the `TextTrimming` property.
        pub fn text_trimming_property() -> StyledProperty<Rc<dyn TextTrimming>> {
            TextBlock::text_trimming_property().add_owner::<ContentPresenter>()
        }
    );

    ferro_property!(
        /// Defines the `LineHeight` property.
        pub fn line_height_property() -> StyledProperty<f64> {
            TextBlock::line_height_property().add_owner::<ContentPresenter>()
        }
    );

    ferro_property!(
        /// Defines the `LetterSpacing` property.
        pub fn letter_spacing_property() -> StyledProperty<f64> {
            TextElement::letter_spacing_property().add_owner::<ContentPresenter>()
        }
    );
} }

// `IsTextScaleFactorEnabled` is registered on its first use, and with the other properties of
// the class only where the build looks properties up by name (#1829, `TypeInfo::LOOKUP_BY_NAME`):
// it matters only to text scaling, which an application opts into. The properties declared
// after it are registered after it, in declaration order, as before.
impl ContentPresenter {
    ferroui_base::ferro_property!(for ContentPresenter;
        /// Defines the `IsTextScaleFactorEnabled` property: whether the text follows the text
        /// size and bold text settings of the system (WinUI's `ContentPresenter.IsTextScaleFactorEnabled`,
        /// [`TextElement::is_text_scale_factor_enabled_property`]). Registered on its first use,
        /// and with the class where the build looks properties up by name.
        pub fn is_text_scale_factor_enabled_property() -> StyledProperty<bool> {
            TextElement::is_text_scale_factor_enabled_property().add_owner::<ContentPresenter>()
        }
    );

    /// Registers `IsTextScaleFactorEnabled` with the properties of the class where the build
    /// looks properties up by name; nothing otherwise (named by the `ferro_properties!` block).
    #[inline]
    fn register_text_scale_factor_enabled() {
        if ferroui_base::TypeInfo::LOOKUP_BY_NAME {
            let _ = Self::is_text_scale_factor_enabled_property();
        }
    }
}

ferroui_base::ferro_properties! { impl ContentPresenter, fn __register_properties_after_text_scale_factor_enabled {
    ferro_property!(
        /// Defines the `MaxLines` property.
        pub fn max_lines_property() -> StyledProperty<i32> {
            TextBlock::max_lines_property().add_owner::<ContentPresenter>()
        }
    );

    ferro_property!(
        /// Defines the `Child` property.
        pub fn child_property() -> DirectProperty<ContentPresenter, Option<Ref<Control>>> {
            FerroProperty::register_direct::<ContentPresenter, _>("Child", |o| o.child(), None, None)
        }
    );

    ferro_property!(
        /// Defines the `Content` property.
        pub fn content_property() -> StyledProperty<Option<BoxedValue>> {
            ContentControl::content_property().add_owner::<ContentPresenter>()
        }
    );

    ferro_property!(
        /// Defines the `ContentTemplate` property.
        pub fn content_template_property() -> StyledProperty<Option<Rc<dyn IDataTemplate>>> {
            ContentControl::content_template_property().add_owner::<ContentPresenter>()
        }
    );

    ferro_property!(
        /// Defines the `ContentTemplateSelector` property.
        pub fn content_template_selector_property() -> StyledProperty<Option<Rc<dyn IDataTemplateSelector>>> {
            ContentControl::content_template_selector_property().add_owner::<ContentPresenter>()
        }
    );

    ferro_property!(
        /// Defines the `HorizontalContentAlignment` property.
        pub fn horizontal_content_alignment_property() -> StyledProperty<HorizontalAlignment> {
            ContentControl::horizontal_content_alignment_property().add_owner::<ContentPresenter>()
        }
    );

    ferro_property!(
        /// Defines the `VerticalContentAlignment` property.
        pub fn vertical_content_alignment_property() -> StyledProperty<VerticalAlignment> {
            ContentControl::vertical_content_alignment_property().add_owner::<ContentPresenter>()
        }
    );

    ferro_property!(
        /// Defines the `Padding` property.
        pub fn padding_property() -> StyledProperty<Thickness> {
            Decorator::padding_property().add_owner::<ContentPresenter>()
        }
    );

    ferro_property!(
        /// Defines the `RecognizesAccessKey` property.
        pub fn recognizes_access_key_property() -> StyledProperty<bool> {
            FerroProperty::register::<ContentPresenter, _>("RecognizesAccessKey", false)
        }
    );
} }

impl ContentPresenter {
    fn static_constructor() {
        Visual::affects_render::<ContentPresenter>(&[
            Self::background_property().as_property(),
            Self::background_sizing_property().as_property(),
            Self::border_brush_property().as_property(),
            Self::border_thickness_property().as_property(),
            Self::box_shadow_property().as_property(),
            Self::corner_radius_property().as_property(),
        ]);
        Layoutable::affects_arrange::<ContentPresenter>(&[
            Self::horizontal_content_alignment_property().as_property(),
            Self::vertical_content_alignment_property().as_property(),
        ]);
        Layoutable::affects_measure::<ContentPresenter>(&[
            Self::border_thickness_property().as_property(),
            Self::padding_property().as_property(),
        ]);
    }

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            child: RefCell::new(None),
            created_child: Cell::new(false),
            recycling_data_template: OptionCell::new(),
            override_data_context: OptionCell::new(),
            layout_thickness: ferroui_base::utilities::AbsentCell::new(),
            scale: Cell::new(0.0),
            host: OptionCell::new(),
            border_renderer: LazyBorderRenderHelper::default(),
        }
    }

    #[optimize(speed)]
    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// A brush with which to paint the background.
    pub fn background(&self) -> Option<Rc<dyn IBrush>> {
        self.get_value(Self::background_property())
    }

    pub fn set_background(&self, value: Option<Rc<dyn IBrush>>) {
        self.set_value(Self::background_property(), value)
    }

    /// How the background is drawn relative to the border.
    pub fn background_sizing(&self) -> BackgroundSizing {
        self.get_value(Self::background_sizing_property())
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
        self.get_value(Self::border_thickness_property())
    }

    pub fn set_border_thickness(&self, value: Thickness) {
        self.set_value(Self::border_thickness_property(), value)
    }

    /// The radius of the border rounded corners.
    pub fn corner_radius(&self) -> CornerRadius {
        self.get_value(Self::corner_radius_property())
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

    /// A brush used to paint the text.
    pub fn foreground(&self) -> Option<Rc<dyn IBrush>> {
        self.get_value(Self::foreground_property())
    }

    pub fn set_foreground(&self, value: Option<Rc<dyn IBrush>>) {
        self.set_value(Self::foreground_property(), value)
    }

    /// The font family.
    pub fn font_family(&self) -> FontFamily {
        self.get_value(Self::font_family_property())
    }

    pub fn set_font_family(&self, value: FontFamily) {
        self.set_value(Self::font_family_property(), value)
    }

    /// The font size.
    pub fn font_size(&self) -> f64 {
        self.get_value(Self::font_size_property())
    }

    pub fn set_font_size(&self, value: f64) {
        self.set_value(Self::font_size_property(), value)
    }

    /// The font style.
    pub fn font_style(&self) -> FontStyle {
        self.get_value(Self::font_style_property())
    }

    pub fn set_font_style(&self, value: FontStyle) {
        self.set_value(Self::font_style_property(), value)
    }

    /// The font weight.
    pub fn font_weight(&self) -> FontWeight {
        self.get_value(Self::font_weight_property())
    }

    pub fn set_font_weight(&self, value: FontWeight) {
        self.set_value(Self::font_weight_property(), value)
    }

    /// The font stretch.
    pub fn font_stretch(&self) -> FontStretch {
        self.get_value(Self::font_stretch_property())
    }

    pub fn set_font_stretch(&self, value: FontStretch) {
        self.set_value(Self::font_stretch_property(), value)
    }

    /// The text alignment.
    pub fn text_alignment(&self) -> TextAlignment {
        self.get_value(Self::text_alignment_property())
    }

    pub fn set_text_alignment(&self, value: TextAlignment) {
        self.set_value(Self::text_alignment_property(), value)
    }

    /// The text wrapping.
    pub fn text_wrapping(&self) -> TextWrapping {
        self.get_value(Self::text_wrapping_property())
    }

    pub fn set_text_wrapping(&self, value: TextWrapping) {
        self.set_value(Self::text_wrapping_property(), value)
    }

    /// The text trimming.
    pub fn text_trimming(&self) -> Rc<dyn TextTrimming> {
        self.get_value(Self::text_trimming_property())
    }

    pub fn set_text_trimming(&self, value: Rc<dyn TextTrimming>) {
        self.set_value(Self::text_trimming_property(), value)
    }

    /// The line height.
    pub fn line_height(&self) -> f64 {
        self.get_value(Self::line_height_property())
    }

    pub fn set_line_height(&self, value: f64) {
        self.set_value(Self::line_height_property(), value)
    }

    /// The letter spacing.
    pub fn letter_spacing(&self) -> f64 {
        self.get_value(Self::letter_spacing_property())
    }

    pub fn set_letter_spacing(&self, value: f64) {
        self.set_value(Self::letter_spacing_property(), value)
    }

    /// Whether the text follows the text size and bold text settings of the system (WinUI's
    /// `IsTextScaleFactorEnabled`): `true` by default, inherited.
    pub fn is_text_scale_factor_enabled(&self) -> bool {
        self.get_value(Self::is_text_scale_factor_enabled_property())
    }

    /// Sets whether the text follows the text size and bold text settings of the system.
    pub fn set_is_text_scale_factor_enabled(&self, value: bool) {
        self.set_value(Self::is_text_scale_factor_enabled_property(), value)
    }

    /// The max lines.
    pub fn max_lines(&self) -> i32 {
        self.get_value(Self::max_lines_property())
    }

    pub fn set_max_lines(&self, value: i32) {
        self.set_value(Self::max_lines_property(), value)
    }

    /// The control displayed by the presenter.
    pub fn child(&self) -> Option<Ref<Control>> {
        self.child.borrow().clone()
    }

    fn set_child(&self, value: Option<Ref<Control>>) {
        self.set_and_raise(Self::child_property(), &self.child, value);
    }

    /// The content to be displayed by the presenter.
    pub fn content(&self) -> Option<BoxedValue> {
        self.get_value(Self::content_property())
    }

    pub fn set_content(&self, value: Option<BoxedValue>) {
        self.set_value(Self::content_property(), value)
    }

    /// The data template used to display the content of the control.
    pub fn content_template(&self) -> Option<Rc<dyn IDataTemplate>> {
        self.get_value(Self::content_template_property())
    }

    pub fn set_content_template(&self, value: Option<Rc<dyn IDataTemplate>>) {
        self.set_value(Self::content_template_property(), value)
    }

    /// The selector of the template of data content without a content template.
    pub fn content_template_selector(&self) -> Option<Rc<dyn IDataTemplateSelector>> {
        self.get_value(Self::content_template_selector_property())
    }

    pub fn set_content_template_selector(&self, value: Option<Rc<dyn IDataTemplateSelector>>) {
        self.set_value(Self::content_template_selector_property(), value)
    }

    /// The template `ContentTemplateSelector` chooses for data content: the selector of the
    /// presenter, else the one of the content control it presents for, which is the container
    /// it is asked with (WinUI's `ContentControl` passes itself). Read only when there is no
    /// content template and the content is not a control.
    fn selected_content_template(&self, content: Option<&BoxedValue>) -> Option<Rc<dyn IDataTemplate>> {
        let content = content?;
        if Control::from_boxed(content).is_some() {
            return None;
        }
        let owner = self.templated_parent().and_then(|parent| parent.cast::<ContentControl>());
        let selector = match self.content_template_selector() {
            Some(selector) => selector,
            None => owner.as_ref()?.content_template_selector()?,
        };
        let container: Ref<Control> = match owner {
            Some(owner) => owner.upcast(),
            None => self.to_ref().upcast(),
        };
        select_data_template(&*selector, Some(content), Some(&container))
    }

    /// The horizontal alignment of the content within the border the
    /// control.
    pub fn horizontal_content_alignment(&self) -> HorizontalAlignment {
        self.get_value(Self::horizontal_content_alignment_property())
    }

    pub fn set_horizontal_content_alignment(&self, value: HorizontalAlignment) {
        self.set_value(Self::horizontal_content_alignment_property(), value)
    }

    /// The vertical alignment of the content within the border of the
    /// control.
    pub fn vertical_content_alignment(&self) -> VerticalAlignment {
        self.get_value(Self::vertical_content_alignment_property())
    }

    pub fn set_vertical_content_alignment(&self, value: VerticalAlignment) {
        self.set_value(Self::vertical_content_alignment_property(), value)
    }

    /// The space between the border and the child control.
    pub fn padding(&self) -> Thickness {
        self.get_value(Self::padding_property())
    }

    pub fn set_padding(&self, value: Thickness) {
        self.set_value(Self::padding_property(), value)
    }

    /// Determine if the presenter should use access text in its style.
    pub fn recognizes_access_key(&self) -> bool {
        self.get_value(Self::recognizes_access_key_property())
    }

    pub fn set_recognizes_access_key(&self, value: bool) {
        self.set_value(Self::recognizes_access_key_property(), value)
    }

    /// The host content control.
    pub fn host(&self) -> Option<Ref<FerroObject>> {
        self.host.upgrade()
    }

    /// Sets the content and the data context of the presenter at once: the
    /// child is created with `data_context` instead of the data context
    /// derived from the content.
    pub fn set_content_with_data_context(&self, content: Option<BoxedValue>, data_context: Option<BoxedValue>) {
        self.override_data_context.set(Some(data_context.clone()));

        // If Content didn't change, `update_child` wasn't called and the
        // override wasn't consumed. Apply the data context directly. The
        // guard also runs when setting the content unwinds.
        struct Finally<'a>(&'a ContentPresenter, Option<BoxedValue>);

        impl Drop for Finally<'_> {
            fn drop(&mut self) {
                let is_set = self.0.override_data_context.is_some();
                if is_set {
                    self.0.override_data_context.set(None);
                    self.0.set_data_context(self.1.take());
                }
            }
        }

        let _finally = Finally(self, data_context);
        self.set_current_value(Self::content_property(), content);
    }

    /// Updates the `child` control based on the `content`.
    ///
    /// Usually the child control is created automatically when
    /// `apply_template` is called; however for this to happen, the control
    /// needs to be attached to a logical tree (if the control is not attached
    /// to the logical tree, it is reasonable to expect that the data
    /// templates needed for the child are not yet available). This method
    /// forces the child to be updated regardless.
    #[optimize(speed)]
    pub fn update_child(&self) {
        let content = self.content();
        self.update_child_with(content);
    }

    fn update_child_with(&self, content: Option<BoxedValue>) {
        let content_template = self.content_template().or_else(|| self.selected_content_template(content.as_ref()));
        let old_child = self.child();
        let new_child = self.create_child(content.as_ref(), old_child.as_ref(), content_template.as_ref());
        #[cfg(feature = "language-binding")]
        let (made, is_other) = (crate::language_binding::content::take_made(), new_child != old_child);

        // Remove the old child if we're not recycling it.
        if new_child != old_child {
            ferroui_base::perf_count!(ContentPresenterChildrenReplaced);
            if let Some(old_child) = &old_child {
                self.visual_children().remove(&old_child.clone().upcast());
                self.with_effective_logical_children(|logical_children| {
                    logical_children.remove(&old_child.clone().upcast());
                });
                old_child.set_inheritance_parent(old_child.parent().map(Ref::upcast::<FerroObject>));
            }
        }

        // Consume the override immediately so any reentrant/cascading calls
        // to `update_child` don't incorrectly apply the stale override.
        let override_data_context = self.override_data_context.take();

        // Set the data context: use the caller-provided override if set,
        // otherwise set to content when a template is present or content
        // isn't a control, or clear for template-less control content.
        let content_is_control = content.as_ref().is_some_and(|content| Control::from_boxed(content).is_some());
        #[cfg(feature = "language-binding")]
        crate::language_binding::content::data_context(
            self,
            made.as_ref(),
            if override_data_context.is_some() {
                crate::language_binding::content::DataOf::Given
            } else if content_template.is_some() || !content_is_control {
                crate::language_binding::content::DataOf::Content(content.as_ref())
            } else {
                crate::language_binding::content::DataOf::Nothing
            },
        );
        if let Some(data_context) = override_data_context {
            self.set_data_context(data_context);
        } else if content_template.is_some() || !content_is_control {
            self.set_data_context(content);
        } else {
            self.clear_value(StyledElement::data_context_property());
        }

        // Update the child.
        match new_child {
            None => self.set_child(None),
            Some(new_child) => {
                if Some(&new_child) != old_child.as_ref() {
                    #[cfg(feature = "language-binding")]
                    Self::take_from_former_presenter(&new_child);
                    new_child.set_inheritance_parent(self.to_ref().upcast::<FerroObject>());
                    self.set_child(Some(new_child.clone()));

                    self.with_effective_logical_children(|logical_children| {
                        let logical: Ref<StyledElement> = new_child.clone().upcast();
                        if !logical_children.contains(&logical) {
                            logical_children.add(logical);
                        }
                    });

                    self.visual_children().add(new_child.upcast());
                }
            }
        }

        #[cfg(feature = "language-binding")]
        if made.is_some() || is_other && !self.has_recycled_child() {
            crate::language_binding::content::child(self, made);
        }
        self.created_child.set(true);
    }

    /// Takes the child from a presenter in no tree. Its template is gone, but what a template of another
    /// language bound to the control itself, and not to the templated parent, still gives it the content.
    // Deviation (DEVIATIONS.md, FerroUI.DotNet): upstream refuses the child.
    #[cfg(feature = "language-binding")]
    fn take_from_former_presenter(child: &Ref<Control>) {
        let Some(former) = child.visual_parent().and_then(|parent| parent.cast::<ContentPresenter>()) else {
            return;
        };
        if former.is_attached_to_visual_tree() || former.is_attached_to_logical_tree() {
            return;
        }
        former.release_child();
        former.created_child.set(false);
        former.recycling_data_template.set(None);
        crate::language_binding::content::child(&former, None);
    }

    /// Removes the child, which is returned.
    fn release_child(&self) -> Option<Ref<Control>> {
        let child = self.child()?;
        self.visual_children().remove(&child.clone().upcast());
        self.with_effective_logical_children(|logical_children| {
            logical_children.remove(&child.clone().upcast());
        });
        child.set_inheritance_parent(child.parent().map(Ref::upcast::<FerroObject>));
        self.set_child(None);
        Some(child)
    }

    /// Whether the child of before waits for the next content.
    #[cfg(feature = "language-binding")]
    fn has_recycled_child(&self) -> bool {
        self.recycling_data_template.with(|template| template.is_some_and(|template| template.1.is_some()))
    }

    /// Runs `f` with the logical children of the host, or with the
    /// presenter's own when it has no host.
    fn with_effective_logical_children(&self, f: impl FnOnce(&FerroList<Ref<StyledElement>>)) {
        let host = self.host();
        match host.as_ref().and_then(|host| as_content_presenter_host(host)) {
            Some(host) => f(host.logical_children()),
            None => f(self.logical_children()),
        }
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

    fn is_reattaching_recycled_container() -> bool {
        REATTACHING_RECYCLED_CONTAINER.with(|depth| depth.get() > 0)
    }

    fn is_clearing_recycled_container() -> bool {
        CLEARING_RECYCLED_CONTAINER.with(|depth| depth.get() > 0)
    }

    pub(crate) fn with_recycled_container_reattach<R>(f: impl FnOnce() -> R) -> R {
        struct Guard;
        impl Drop for Guard {
            fn drop(&mut self) {
                REATTACHING_RECYCLED_CONTAINER.with(|depth| depth.set(depth.get().saturating_sub(1)));
            }
        }
        REATTACHING_RECYCLED_CONTAINER.with(|depth| depth.set(depth.get() + 1));
        let _guard = Guard;
        f()
    }

    pub(crate) fn with_recycled_container_clear<R>(f: impl FnOnce() -> R) -> R {
        struct Guard;
        impl Drop for Guard {
            fn drop(&mut self) {
                CLEARING_RECYCLED_CONTAINER.with(|depth| depth.set(depth.get().saturating_sub(1)));
            }
        }
        CLEARING_RECYCLED_CONTAINER.with(|depth| depth.set(depth.get() + 1));
        let _guard = Guard;
        f()
    }

    fn template_supports_recycling(template: &Rc<dyn IDataTemplate>) -> bool {
        if let Some(any) = template.as_any() {
            if let Some(func) = any.downcast_ref::<FuncDataTemplate>() {
                return func.supports_recycling();
            }
            if let Some(tree) = any.downcast_ref::<crate::templates::FuncTreeDataTemplate>() {
                return tree.supports_recycling();
            }
        }
        true
    }

    fn stash_recycled_child(&self, child: Option<Ref<Control>>) {
        if Self::is_clearing_recycled_container() {
            if let Some(mut prev) = self.recycling_data_template.take() {
                if Self::template_supports_recycling(&prev.0) {
                    if let Some(child) = child {
                        prev.1 = Some(child);
                    }
                    self.recycling_data_template.set(Some(prev));
                    return;
                }
            }
        }
        self.recycling_data_template.set(None);
    }

    fn verify_scale(&self) {
        let current_scale = LayoutHelper::get_layout_scale(self);
        if MathUtilities::are_close(current_scale, self.scale.get()) {
            return;
        }

        self.scale.set(current_scale);
        self.layout_thickness.set(None);
    }

    fn create_child(
        &self,
        content: Option<&BoxedValue>,
        old_child: Option<&Ref<Control>>,
        template: Option<&Rc<dyn IDataTemplate>>,
    ) -> Option<Ref<Control>> {
        let mut new_child = content.and_then(Control::from_boxed);

        // We want to allow creating the child from the template, if the
        // content is null. But it's important to not use data templates,
        // otherwise every content presenter without content set would get a
        // child.
        if (new_child.is_none() && (content.is_some() || template.is_some()))
            || (new_child.is_some() && template.is_some())
        {
            #[cfg(not(feature = "language-binding"))]
            let matched = self.find_data_template(content, template);
            #[cfg(feature = "language-binding")]
            let matched = crate::language_binding::content::search(
                || crate::language_binding::content::Search {
                    presenter: self.to_ref(),
                    before: self.recycling_data_template.with(|template| {
                        let (template, stashed) = &**template?;
                        Some((template.clone(), old_child.or(stashed.as_ref())?.clone()))
                    }),
                },
                || self.find_data_template(content, template),
            );
            if content.is_none() && matched.is_none() {
                // No template explicitly matches `None` (e.g. a recycled container whose
                // `Content` was cleared while `ContentTemplate` is still set): stash the
                // recyclable child only while clearing a container into a recycle pool.
                self.stash_recycled_child(old_child.cloned());
                return None;
            }
            let data_template: Rc<dyn IDataTemplate> = match matched {
                Some(data_template) => data_template,
                None if self.recognizes_access_key() => FuncDataTemplate::access(),
                None => FuncDataTemplate::default_template(),
            };

            if let Some(rdt) = data_template.as_recycling_data_template() {
                let prev = self.recycling_data_template.take();
                let (to_recycle, reused_box) = match prev {
                    Some(mut entry) if std::ptr::addr_eq(Rc::as_ptr(&entry.0), Rc::as_ptr(&data_template)) => {
                        let stashed = entry.1.take();
                        (old_child.cloned().or(stashed), Some(entry))
                    }
                    _ => (None, None),
                };
                new_child = rdt.build_with_existing(content, to_recycle);
                if Self::template_supports_recycling(&data_template) {
                    let next_entry = match reused_box {
                        Some(entry) => entry,
                        None => Box::new((data_template.clone(), None)),
                    };
                    self.recycling_data_template.set(Some(next_entry));
                }
            } else {
                new_child = data_template.build(&content.cloned());
                self.recycling_data_template.set(None);
            }
        } else if content.is_none() {
            // Preserve any recyclable child across `clear_container_for_item_override`
            // (which clears both `Content` and `ContentTemplate`) when pooling.
            self.stash_recycled_child(old_child.cloned());
        } else {
            self.recycling_data_template.set(None);
        }

        new_child
    }

    /// Arranges the child within `final_size`, with the origin of the
    /// content area displaced by `offset`.
    pub fn arrange_override_impl(&self, final_size: Size, offset: Vector) -> Size {
        let Some(child) = self.child() else { return final_size };

        let use_layout_rounding = self.use_layout_rounding();
        let scale = LayoutHelper::get_layout_scale(self);
        let mut padding = self.padding();
        let mut border_thickness = self.border_thickness();

        if use_layout_rounding {
            padding = LayoutHelper::round_layout_thickness(padding, scale);
            border_thickness = LayoutHelper::round_layout_thickness(border_thickness, scale);
        }

        padding = padding + border_thickness;
        let horizontal_content_alignment = self.horizontal_content_alignment();
        let vertical_content_alignment = self.vertical_content_alignment();
        let mut available_size = final_size;
        let mut size_for_child = available_size;
        let mut origin_x = offset.x;
        let mut origin_y = offset.y;
        let desired_size = self.desired_size();

        if horizontal_content_alignment != HorizontalAlignment::Stretch {
            size_for_child = size_for_child.with_width(size_for_child.width.min(desired_size.width));
        }

        if vertical_content_alignment != VerticalAlignment::Stretch {
            size_for_child = size_for_child.with_height(size_for_child.height.min(desired_size.height));
        }

        if use_layout_rounding {
            size_for_child = LayoutHelper::round_layout_size_up(size_for_child, scale);
            available_size = LayoutHelper::round_layout_size_up(available_size, scale);
        }

        match horizontal_content_alignment {
            HorizontalAlignment::Center => origin_x += (available_size.width - size_for_child.width) / 2.0,
            HorizontalAlignment::Right => origin_x += available_size.width - size_for_child.width,
            _ => {}
        }

        match vertical_content_alignment {
            VerticalAlignment::Center => origin_y += (available_size.height - size_for_child.height) / 2.0,
            VerticalAlignment::Bottom => origin_y += available_size.height - size_for_child.height,
            _ => {}
        }

        let mut origin = Point::new(origin_x, origin_y);

        if use_layout_rounding {
            origin = LayoutHelper::round_layout_point(origin, scale);
        }

        let bounds_for_child = Rect::from_position_size(origin, size_for_child).deflate_thickness(padding);

        child.arrange(bounds_for_child);

        final_size
    }

    /// Called when the `Content` or `ContentTemplate` property changes.
    fn content_changed(&self, e: &FerroPropertyChangedEventArgs<'_>) {
        self.created_child.set(false);

        if self.is_attached_to_logical_tree() {
            if e.property().name() == "Content" {
                self.update_child_with(e.get_new_value::<Option<BoxedValue>>());
            } else {
                self.update_child();
            }
        } else if let Some(child) = self.release_child() {
            if self.content().is_none() {
                self.stash_recycled_child(Some(child));
            } else {
                self.recycling_data_template.set(None);
            }
            #[cfg(feature = "language-binding")]
            if !self.has_recycled_child() {
                crate::language_binding::content::child(self, None);
            }
        }

        self.update_pseudo_classes();
        self.invalidate_measure();
    }

    fn update_pseudo_classes(&self) {
        self.set_pseudo_class(":empty", self.content().is_none());
    }

    fn templated_parent_changed(&self, e: &FerroPropertyChangedEventArgs<'_>) {
        let new_value = e.get_new_value::<Option<Ref<FerroObject>>>();
        let registered = new_value.as_ref().is_some_and(|parent| {
            #[cfg(feature = "language-binding")]
            if let Some(registered) = crate::language_binding::content::register(parent, self) {
                return registered;
            }
            as_content_presenter_host(parent).is_some_and(|host| host.register_content_presenter(self))
        });
        self.host.set(if registered { new_value.as_ref().map(Ref::downgrade) } else { None });
    }
}

impl ContentPresenter {
    /// Appends the text that describes the presenter in diagnostics: the base description,
    /// its host and, with the content, its content.
    pub(crate) fn build_debug_display(&self, builder: &mut String, include_content: bool) {
        build_base_debug_display(self, builder);

        let host: Option<BoxedValue> = self.host().map(|host| Rc::new(host) as BoxedValue);
        append_optional_boxed_value(builder, "Host", host.as_ref(), false);

        if include_content {
            append_optional_boxed_value(builder, "Content", self.content().as_ref(), true);
        }
    }
}
