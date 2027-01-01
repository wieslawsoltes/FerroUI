//! Virtualization-aware [`VirtualImage`] control with viewport gating, offscreen handle release,
//! scroll debounce, quantized automatic pixel downsampling, placeholders/fallbacks, and RAII cleanup.

use crate::decode_size::{DecodeSizeCalculator, DEFAULT_DECODE_SIZE_STEP};
use crate::handle::{RequestGenerationGate, RequestToken};
use crate::pipeline::{ImageLoaderRef, VirtualImagePipeline};
use crate::types::{ImageFetchRequest, ImageLoadPriority, ImageLoadState};
use ferroui_base::data::BindingPriority;
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{
    EffectiveViewportChangedEventArgs, HorizontalAlignment, Layoutable, LayoutableImpl,
    LayoutableImplExt, VerticalAlignment,
};
use ferroui_base::logical_tree::LogicalTreeAttachmentEventArgs;
use ferroui_base::media::{DrawingContext, IImage, MediaExtensions, Stretch, StretchDirection};
use ferroui_base::reactive::Subscription;
use ferroui_base::threading::{Dispatcher, DispatcherPriority, DispatcherTimer};
use ferroui_base::utilities::Uri;
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_properties, ferro_property, instantiate, CornerRadius,
    DirectProperty, FerroObjectImpl, FerroObjectImplExt, FerroProperty,
    FerroPropertyChangedEventArgs, Rect, Ref, RoundedRect, Size, StyledElementImpl,
    StyledElementImplExt, StyledProperty, Upcast, Visual, VisualImpl, VisualImplExt,
    VisualTreeAttachmentEventArgs, WeakRef,
};
use ferroui_controls::{Control, ControlImpl, TopLevel};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// Default debounce delay in milliseconds for rapid scrolling (`35 ms`).
pub const DEFAULT_DEBOUNCE_DELAY_MS: i32 = 35;
/// Default viewport preload margin in DIPs (`120.0`).
pub const DEFAULT_VIEWPORT_PRELOAD_MARGIN: f64 = 120.0;

/// Virtualization-aware FerroUI image control with viewport gating, offscreen handle release,
/// scroll debouncing, automatic DPI-aware pixel downsampling, placeholder/fallback display,
/// rounded clipping, and deterministic RAII resource cleanup.
#[repr(C)]
pub struct VirtualImage {
    base: Control,
    gate: RequestGenerationGate,
    current_image: RefCell<Option<Rc<dyn IImage>>>,
    is_loading: Cell<bool>,
    state: Cell<ImageLoadState>,
    failure: RefCell<Option<String>>,
    viewport_subscription: RefCell<Option<Subscription>>,
    has_viewport_observation: Cell<bool>,
    is_strictly_visible: Cell<bool>,
    is_within_preload_margin: Cell<bool>,
    active_decode_width: Cell<i32>,
    active_decode_height: Cell<i32>,
    disposed: Cell<bool>,
}

ferro_class!(VirtualImage: Control);
ferroui_base::ferro_class_info!(VirtualImage { new: VirtualImage::new });
ferro_impl_classes!(VirtualImage: InteractiveImpl, InputElementImpl, ControlImpl);

impl Drop for VirtualImage {
    fn drop(&mut self) {
        self.dispose();
    }
}

#[ferroui_base::ferro_override]
impl FerroObjectImpl for VirtualImage {
    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);
        if this.disposed.get() {
            return;
        }
        let prop = change.property();
        if prop == Self::source_property().as_property()
            || prop == Self::base_uri_property().as_property()
            || prop == Self::pipeline_property().as_property()
            || prop == Self::decode_width_property().as_property()
            || prop == Self::decode_height_property().as_property()
            || prop == Self::decode_size_step_property().as_property()
            || prop == Self::auto_decode_size_property().as_property()
            || prop == Self::format_hint_property().as_property()
        {
            this.schedule_load();
        } else if prop == Self::placeholder_image_property().as_property()
            || prop == Self::fallback_image_property().as_property()
            || prop == Self::stretch_property().as_property()
            || prop == Self::stretch_direction_property().as_property()
        {
            this.invalidate_measure();
            this.invalidate_visual();
        } else if prop == Self::corner_radius_property().as_property() {
            this.invalidate_visual();
        } else if prop == Visual::is_visible_property().as_property() {
            if !this.is_visible() && this.release_when_offscreen() {
                this.release_offscreen();
            } else if this.is_visible() {
                this.schedule_load();
            }
        } else if prop == Visual::bounds_property().as_property()
            && this.auto_decode_size()
            && this.state() == ImageLoadState::Loaded
        {
            let (target_w, target_h) = this.compute_target_decode_size();
            if target_w > this.active_decode_width.get()
                || target_h > this.active_decode_height.get()
            {
                this.schedule_load();
            }
        }
    }
}

ferroui_base::ferro_overrides! { impl StyledElementImpl for VirtualImage {
    fn on_detached_from_logical_tree(this: &Self, e: &LogicalTreeAttachmentEventArgs) {
        if !this.disposed.get() {
            this.release_offscreen();
        }
        Self::parent_on_detached_from_logical_tree(this, e);
    }
} }

#[ferroui_base::ferro_override]
impl VisualImpl for VirtualImage {
    fn on_attached_to_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_attached_to_visual_tree(this, e);
        this.ensure_viewport_subscription();
        if !this.disposed.get() && this.has_non_empty_source() {
            this.schedule_load();
        }
    }

    fn on_detached_from_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        this.viewport_subscription.borrow_mut().take();
        this.has_viewport_observation.set(false);
        this.release_all(ImageLoadState::Unloaded);
        Self::parent_on_detached_from_visual_tree(this, e);
    }

    fn render(this: &Self, context: &mut DrawingContext) {
        if let Some(display) = this.display_image() {
            let bounds = this.bounds();
            if bounds.width > 0.0 && bounds.height > 0.0 {
                let source_size = display.size();
                if source_size.width > 0.0 && source_size.height > 0.0 {
                    let viewport = Rect::from_size(bounds.size());
                    let scale = MediaExtensions::calculate_scaling(
                        this.stretch(),
                        bounds.size(),
                        source_size,
                        this.stretch_direction(),
                    );
                    let scaled_size = Size::new(source_size.width * scale.x, source_size.height * scale.y);
                    let dest_rect = viewport
                        .center_rect(Rect::from_size(scaled_size))
                        .intersect(viewport);
                    if scale.x > 0.0 && scale.y > 0.0 && dest_rect.width > 0.0 && dest_rect.height > 0.0 {
                        let source_rect = Rect::from_size(source_size).center_rect(Rect::from_size(
                            Size::new(dest_rect.width / scale.x, dest_rect.height / scale.y),
                        ));
                        let cr = this.corner_radius();
                        let clip = if cr != CornerRadius::default() {
                            Some(context.push_rounded_clip(RoundedRect::from_radii(
                                viewport,
                                cr.top_left,
                                cr.top_right,
                                cr.bottom_right,
                                cr.bottom_left,
                            )))
                        } else {
                            None
                        };
                        context.draw_image_with_rects(&*display, source_rect, dest_rect);
                        if let Some(state) = clip {
                            context.pop(state);
                        }
                        return;
                    }
                }
            }
        }
        Self::parent_render(this, context);
    }

    fn bypass_flow_direction_policies(_this: &Self) -> bool {
        true
    }
}

#[ferroui_base::ferro_override]
impl LayoutableImpl for VirtualImage {
    fn measure_override(this: &Self, available_size: Size) -> Size {
        if let Some(display) = this.display_image() {
            return MediaExtensions::calculate_size(
                this.stretch(),
                available_size,
                display.size(),
                this.stretch_direction(),
            );
        }
        if this.horizontal_alignment() == HorizontalAlignment::Stretch
            && this.vertical_alignment() == VerticalAlignment::Stretch
            && available_size.width.is_finite()
            && available_size.height.is_finite()
        {
            return available_size;
        }
        Self::parent_measure_override(this, available_size)
    }

    fn arrange_override(this: &Self, final_size: Size) -> Size {
        if let Some(display) = this.display_image() {
            return MediaExtensions::calculate_size(
                this.stretch(),
                final_size,
                display.size(),
                this.stretch_direction(),
            );
        }
        if this.horizontal_alignment() == HorizontalAlignment::Stretch
            && this.vertical_alignment() == VerticalAlignment::Stretch
        {
            return final_size;
        }
        Self::parent_arrange_override(this, final_size)
    }
}

ferro_properties! { impl VirtualImage {
    ferro_property!(
        /// Defines the `Source` property (URL, file path, FerroUI asset path, or `data:` URI).
        pub fn source_property() -> StyledProperty<Option<String>> {
            FerroProperty::register::<VirtualImage, _>("Source", None)
        }
    );

    ferro_property!(
        /// Defines the optional `BaseUri` property used to resolve relative asset paths.
        pub fn base_uri_property() -> StyledProperty<Option<Uri>> {
            FerroProperty::register::<VirtualImage, _>("BaseUri", None)
        }
    );

    ferro_property!(
        /// Defines the optional custom `Pipeline` property; falls back to [`VirtualImagePipeline::default_pipeline`].
        pub fn pipeline_property() -> StyledProperty<Option<ImageLoaderRef>> {
            FerroProperty::register::<VirtualImage, _>("Pipeline", None)
        }
    );

    ferro_property!(
        /// Defines the `PlaceholderImage` displayed while loading or deferred offscreen.
        pub fn placeholder_image_property() -> StyledProperty<Option<Rc<dyn IImage>>> {
            FerroProperty::register::<VirtualImage, _>("PlaceholderImage", None)
        }
    );

    ferro_property!(
        /// Defines the `FallbackImage` displayed when loading fails or source is empty.
        pub fn fallback_image_property() -> StyledProperty<Option<Rc<dyn IImage>>> {
            FerroProperty::register::<VirtualImage, _>("FallbackImage", None)
        }
    );

    ferro_property!(
        /// Defines the `Stretch` mode controlling how the image fills the control bounds.
        pub fn stretch_property() -> StyledProperty<Stretch> {
            FerroProperty::register::<VirtualImage, _>("Stretch", Stretch::Uniform)
        }
    );

    ferro_property!(
        /// Defines the `StretchDirection` mode controlling scaling direction.
        pub fn stretch_direction_property() -> StyledProperty<StretchDirection> {
            FerroProperty::register::<VirtualImage, _>("StretchDirection", StretchDirection::Both)
        }
    );

    ferro_property!(
        /// Defines the `CornerRadius` used to clip the rendered image.
        pub fn corner_radius_property() -> StyledProperty<CornerRadius> {
            FerroProperty::register::<VirtualImage, _>("CornerRadius", CornerRadius::default())
        }
    );

    ferro_property!(
        /// Defines `AutoDecodeSize` (default `true`): computes quantized decode dimensions from layout bounds and DPI.
        pub fn auto_decode_size_property() -> StyledProperty<bool> {
            FerroProperty::register::<VirtualImage, _>("AutoDecodeSize", true)
        }
    );

    ferro_property!(
        /// Defines explicit maximum `DecodeWidth` in physical pixels.
        pub fn decode_width_property() -> StyledProperty<Option<i32>> {
            FerroProperty::register::<VirtualImage, _>("DecodeWidth", None)
        }
    );

    ferro_property!(
        /// Defines explicit maximum `DecodeHeight` in physical pixels.
        pub fn decode_height_property() -> StyledProperty<Option<i32>> {
            FerroProperty::register::<VirtualImage, _>("DecodeHeight", None)
        }
    );

    ferro_property!(
        /// Defines `DecodeSizeStep` (default `32` px) used to quantize automatic decode dimensions.
        pub fn decode_size_step_property() -> StyledProperty<i32> {
            FerroProperty::register::<VirtualImage, _>("DecodeSizeStep", DEFAULT_DECODE_SIZE_STEP)
        }
    );

    ferro_property!(
        /// Defines `DebounceDelayMs` (default `35` ms) to avoid redundant work during fast scrolling.
        pub fn debounce_delay_ms_property() -> StyledProperty<i32> {
            FerroProperty::register::<VirtualImage, _>("DebounceDelayMs", DEFAULT_DEBOUNCE_DELAY_MS)
        }
    );

    ferro_property!(
        /// Defines `LoadOnlyWhenInViewport` (default `true`): defers loading while outside viewport + preload margin.
        pub fn load_only_when_in_viewport_property() -> StyledProperty<bool> {
            FerroProperty::register::<VirtualImage, _>("LoadOnlyWhenInViewport", true)
        }
    );

    ferro_property!(
        /// Defines `ViewportPreloadMargin` in DIPs (default `120.0`).
        pub fn viewport_preload_margin_property() -> StyledProperty<f64> {
            FerroProperty::register::<VirtualImage, _>("ViewportPreloadMargin", DEFAULT_VIEWPORT_PRELOAD_MARGIN)
        }
    );

    ferro_property!(
        /// Defines `ReleaseWhenOffscreen` (default `true`): drops the active handle when outside viewport + preload margin.
        pub fn release_when_offscreen_property() -> StyledProperty<bool> {
            FerroProperty::register::<VirtualImage, _>("ReleaseWhenOffscreen", true)
        }
    );

    ferro_property!(
        /// Defines optional explicit `Priority` override for pipeline scheduling.
        pub fn priority_property() -> StyledProperty<Option<ImageLoadPriority>> {
            FerroProperty::register::<VirtualImage, _>("Priority", None)
        }
    );

    ferro_property!(
        /// Defines optional explicit `FormatHint` (extension or MIME type).
        pub fn format_hint_property() -> StyledProperty<Option<String>> {
            FerroProperty::register::<VirtualImage, _>("FormatHint", None)
        }
    );

    ferro_property!(
        /// Read-only `IsLoading` direct property.
        pub fn is_loading_property() -> DirectProperty<VirtualImage, bool> {
            FerroProperty::register_direct::<VirtualImage, _>("IsLoading", |o| o.is_loading(), None, false)
        }
    );

    ferro_property!(
        /// Read-only `State` direct property.
        pub fn state_property() -> DirectProperty<VirtualImage, ImageLoadState> {
            FerroProperty::register_direct::<VirtualImage, _>(
                "State",
                |o| o.state(),
                None,
                ImageLoadState::Unloaded,
            )
        }
    );

    ferro_property!(
        /// Read-only `Failure` direct property containing the last error description (if any).
        pub fn failure_property() -> DirectProperty<VirtualImage, Option<String>> {
            FerroProperty::register_direct::<VirtualImage, _>("Failure", |o| o.failure(), None, None)
        }
    );

    ferro_property!(
        /// Read-only `CurrentImage` direct property holding the currently loaded image.
        pub fn current_image_property() -> DirectProperty<VirtualImage, Option<Rc<dyn IImage>>> {
            FerroProperty::register_direct::<VirtualImage, _>(
                "CurrentImage",
                |o| o.current_image(),
                None,
                None,
            )
        }
    );
} }

impl VirtualImage {
    fn static_constructor() {
        Visual::affects_render::<VirtualImage>(&[
            Self::current_image_property().as_property(),
            Self::placeholder_image_property().as_property(),
            Self::fallback_image_property().as_property(),
            Self::stretch_property().as_property(),
            Self::stretch_direction_property().as_property(),
            Self::corner_radius_property().as_property(),
            Self::state_property().as_property(),
        ]);
        Layoutable::affects_measure::<VirtualImage>(&[
            Self::current_image_property().as_property(),
            Self::placeholder_image_property().as_property(),
            Self::fallback_image_property().as_property(),
            Self::stretch_property().as_property(),
            Self::stretch_direction_property().as_property(),
            Self::state_property().as_property(),
        ]);
        ferroui_controls::automation::AutomationProperties::control_type_override_property()
            .override_default_value::<VirtualImage>(Some(
                ferroui_controls::automation::peers::AutomationControlType::Image,
            ));
    }

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            gate: RequestGenerationGate::new(),
            current_image: RefCell::new(None),
            is_loading: Cell::new(false),
            state: Cell::new(ImageLoadState::Unloaded),
            failure: RefCell::new(None),
            viewport_subscription: RefCell::new(None),
            has_viewport_observation: Cell::new(false),
            is_strictly_visible: Cell::new(true),
            is_within_preload_margin: Cell::new(true),
            active_decode_width: Cell::new(0),
            active_decode_height: Cell::new(0),
            disposed: Cell::new(false),
        }
    }

    /// Creates a new [`VirtualImage`] control.
    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// Image source URL, local path, FerroUI asset path, or `data:` URI.
    pub fn source(&self) -> Option<String> {
        self.get_value(Self::source_property())
    }
    pub fn set_source(&self, value: Option<String>) {
        self.set_value(Self::source_property(), value);
    }

    /// Optional base URI for relative asset resolution.
    pub fn base_uri(&self) -> Option<Uri> {
        self.get_value(Self::base_uri_property())
    }
    pub fn set_base_uri(&self, value: Option<Uri>) {
        self.set_value(Self::base_uri_property(), value);
    }

    /// Optional per-control image pipeline override.
    pub fn pipeline(&self) -> Option<ImageLoaderRef> {
        self.get_value(Self::pipeline_property())
    }
    pub fn set_pipeline(&self, value: Option<ImageLoaderRef>) {
        self.set_value(Self::pipeline_property(), value);
    }

    /// Image displayed while loading or deferred offscreen.
    pub fn placeholder_image(&self) -> Option<Rc<dyn IImage>> {
        self.get_value(Self::placeholder_image_property())
    }
    pub fn set_placeholder_image(&self, value: Option<Rc<dyn IImage>>) {
        self.set_value(Self::placeholder_image_property(), value);
    }

    /// Image displayed when loading fails or source is empty.
    pub fn fallback_image(&self) -> Option<Rc<dyn IImage>> {
        self.get_value(Self::fallback_image_property())
    }
    pub fn set_fallback_image(&self, value: Option<Rc<dyn IImage>>) {
        self.set_value(Self::fallback_image_property(), value);
    }

    /// Stretch mode for rendering.
    pub fn stretch(&self) -> Stretch {
        self.get_value(Self::stretch_property())
    }
    pub fn set_stretch(&self, value: Stretch) {
        self.set_value(Self::stretch_property(), value);
    }

    /// Stretch direction for rendering.
    pub fn stretch_direction(&self) -> StretchDirection {
        self.get_value(Self::stretch_direction_property())
    }
    pub fn set_stretch_direction(&self, value: StretchDirection) {
        self.set_value(Self::stretch_direction_property(), value);
    }

    /// Corner radius clip applied when rendering.
    pub fn corner_radius(&self) -> CornerRadius {
        self.get_value(Self::corner_radius_property())
    }
    pub fn set_corner_radius(&self, value: CornerRadius) {
        self.set_value(Self::corner_radius_property(), value);
    }

    /// Whether decode dimensions are computed automatically from bounds and render scaling.
    pub fn auto_decode_size(&self) -> bool {
        self.get_value(Self::auto_decode_size_property())
    }
    pub fn set_auto_decode_size(&self, value: bool) {
        self.set_value(Self::auto_decode_size_property(), value);
    }

    /// Explicit target decode width in physical pixels.
    pub fn decode_width(&self) -> Option<i32> {
        self.get_value(Self::decode_width_property())
    }
    pub fn set_decode_width(&self, value: Option<i32>) {
        self.set_value(Self::decode_width_property(), value);
    }

    /// Explicit target decode height in physical pixels.
    pub fn decode_height(&self) -> Option<i32> {
        self.get_value(Self::decode_height_property())
    }
    pub fn set_decode_height(&self, value: Option<i32>) {
        self.set_value(Self::decode_height_property(), value);
    }

    /// Quantization step in pixels for automatic decode sizing.
    pub fn decode_size_step(&self) -> i32 {
        self.get_value(Self::decode_size_step_property())
    }
    pub fn set_decode_size_step(&self, value: i32) {
        self.set_value(Self::decode_size_step_property(), value);
    }

    /// Debounce delay in milliseconds (`0` disables debouncing).
    pub fn debounce_delay_ms(&self) -> i32 {
        self.get_value(Self::debounce_delay_ms_property())
    }
    pub fn set_debounce_delay_ms(&self, value: i32) {
        self.set_value(Self::debounce_delay_ms_property(), value);
    }

    /// Whether loading is deferred until the control intersects the viewport + preload margin.
    pub fn load_only_when_in_viewport(&self) -> bool {
        self.get_value(Self::load_only_when_in_viewport_property())
    }
    pub fn set_load_only_when_in_viewport(&self, value: bool) {
        self.set_value(Self::load_only_when_in_viewport_property(), value);
    }

    /// Extra margin in DIPs around the effective viewport for eager preloading.
    pub fn viewport_preload_margin(&self) -> f64 {
        self.get_value(Self::viewport_preload_margin_property())
    }
    pub fn set_viewport_preload_margin(&self, value: f64) {
        self.set_value(Self::viewport_preload_margin_property(), value);
    }

    /// Whether active handles are released when scrolling outside the viewport + preload margin.
    pub fn release_when_offscreen(&self) -> bool {
        self.get_value(Self::release_when_offscreen_property())
    }
    pub fn set_release_when_offscreen(&self, value: bool) {
        self.set_value(Self::release_when_offscreen_property(), value);
    }

    /// Optional explicit scheduling priority.
    pub fn priority(&self) -> Option<ImageLoadPriority> {
        self.get_value(Self::priority_property())
    }
    pub fn set_priority(&self, value: Option<ImageLoadPriority>) {
        self.set_value(Self::priority_property(), value);
    }

    /// Optional explicit format hint (extension or MIME type).
    pub fn format_hint(&self) -> Option<String> {
        self.get_value(Self::format_hint_property())
    }
    pub fn set_format_hint(&self, value: Option<String>) {
        self.set_value(Self::format_hint_property(), value);
    }

    /// Whether a load operation is currently in progress.
    pub fn is_loading(&self) -> bool {
        self.is_loading.get()
    }

    /// Current loading lifecycle state.
    pub fn state(&self) -> ImageLoadState {
        self.state.get()
    }

    /// Last failure description, if any.
    pub fn failure(&self) -> Option<String> {
        self.failure.borrow().clone()
    }

    /// Currently loaded image (if [`ImageLoadState::Loaded`]).
    pub fn current_image(&self) -> Option<Rc<dyn IImage>> {
        self.current_image.borrow().clone()
    }

    /// Returns `true` if the control currently holds a live [`crate::ImageHandle`].
    pub fn has_active_handle(&self) -> bool {
        self.gate.has_active_handle()
    }

    /// Forces a reload of the current `Source` (e.g. retrying after failure).
    pub fn reload(&self) {
        if self.disposed.get() || !self.is_attached_to_visual_tree() {
            return;
        }
        self.schedule_load();
    }

    /// Deterministically cancels in-flight loads, releases the active handle, and unsubscribes viewport hooks.
    pub fn dispose(&self) {
        if self.disposed.replace(true) {
            return;
        }
        self.viewport_subscription.borrow_mut().take();
        self.set_current_image_internal(None);
        self.set_is_loading_internal(false);
        self.set_state_internal(ImageLoadState::Unloaded);
        self.gate.dispose();
    }

    /// Feeds a viewport observation directly (used by `EffectiveViewportChanged` and tests).
    pub fn handle_effective_viewport(&self, viewport: Rect) {
        if self.disposed.get() {
            return;
        }
        self.has_viewport_observation.set(true);
        let local_rect = self.effective_local_rect();
        let has_area = viewport.width > 0.0 && viewport.height > 0.0;
        let strictly_visible = has_area && viewport.intersects(local_rect);
        let margin = self.viewport_preload_margin().max(0.0);
        let within_margin = has_area && viewport.inflate(margin).intersects(local_rect);

        let was_within = self.is_within_preload_margin.get();
        self.is_strictly_visible.set(strictly_visible);
        self.is_within_preload_margin.set(within_margin);

        if !within_margin {
            let st = self.state();
            if self.release_when_offscreen()
                && matches!(st, ImageLoadState::Loaded | ImageLoadState::Loading)
            {
                self.release_offscreen();
            } else if self.load_only_when_in_viewport()
                && st == ImageLoadState::Unloaded
                && self.has_non_empty_source()
            {
                self.set_state_internal(ImageLoadState::DeferredOffscreen);
            }
            return;
        }

        if (!was_within || self.state() == ImageLoadState::DeferredOffscreen)
            && self.is_attached_to_visual_tree()
            && self.has_non_empty_source()
        {
            self.schedule_load();
        }
    }

    fn ensure_viewport_subscription(&self) {
        if self.viewport_subscription.borrow().is_some() {
            return;
        }
        let weak: WeakRef<VirtualImage> = self.to_ref().downgrade();
        let sub = self.effective_viewport_changed(move |args: &EffectiveViewportChangedEventArgs| {
            if let Some(this) = weak.upgrade() {
                this.handle_effective_viewport(args.effective_viewport());
            }
        });
        *self.viewport_subscription.borrow_mut() = Some(sub);
    }

    fn has_non_empty_source(&self) -> bool {
        self.source().is_some_and(|s| !s.trim().is_empty())
    }

    fn effective_local_rect(&self) -> Rect {
        let b = self.bounds();
        let w = if b.width > 0.0 {
            b.width
        } else {
            let explicit = self.width();
            if explicit.is_finite() && explicit > 0.0 {
                explicit
            } else {
                1.0
            }
        };
        let h = if b.height > 0.0 {
            b.height
        } else {
            let explicit = self.height();
            if explicit.is_finite() && explicit > 0.0 {
                explicit
            } else {
                1.0
            }
        };
        Rect::new(0.0, 0.0, w, h)
    }

    fn compute_target_decode_size(&self) -> (i32, i32) {
        let b = self.bounds();
        let w = if b.width > 0.0 {
            b.width
        } else {
            let ew = self.width();
            if ew.is_finite() && ew > 0.0 { ew } else { 0.0 }
        };
        let h = if b.height > 0.0 {
            b.height
        } else {
            let eh = self.height();
            if eh.is_finite() && eh > 0.0 { eh } else { 0.0 }
        };
        let scaling = TopLevel::get_top_level(Some(self.upcast()))
            .map(|tl| tl.render_scaling())
            .unwrap_or(1.0);
        DecodeSizeCalculator::compute(
            Size::new(w, h),
            scaling,
            self.decode_width(),
            self.decode_height(),
            self.auto_decode_size(),
            self.decode_size_step(),
        )
    }

    fn display_image(&self) -> Option<Rc<dyn IImage>> {
        if let Some(img) = self.current_image() {
            return Some(img);
        }
        match self.state() {
            ImageLoadState::Loading | ImageLoadState::DeferredOffscreen => self.placeholder_image(),
            ImageLoadState::Failed | ImageLoadState::Unloaded | ImageLoadState::Canceled => {
                self.fallback_image().or_else(|| self.placeholder_image())
            }
            ImageLoadState::Loaded => self.fallback_image().or_else(|| self.placeholder_image()),
        }
    }

    fn release_offscreen(&self) {
        self.set_current_image_internal(None);
        self.gate.cancel_and_release();
        self.set_is_loading_internal(false);
        self.set_state_internal(ImageLoadState::DeferredOffscreen);
    }

    fn release_all(&self, target_state: ImageLoadState) {
        self.set_current_image_internal(None);
        self.gate.cancel_and_release();
        self.set_is_loading_internal(false);
        self.set_failure_internal(None);
        self.set_state_internal(target_state);
    }

    fn schedule_load(&self) {
        if self.disposed.get() {
            return;
        }
        if !self.is_attached_to_visual_tree() || !self.is_visible() {
            self.release_all(ImageLoadState::Unloaded);
            return;
        }
        let Some(source) = self.source().filter(|s| !s.trim().is_empty()) else {
            self.release_all(ImageLoadState::Unloaded);
            return;
        };
        if self.load_only_when_in_viewport()
            && self.has_viewport_observation.get()
            && !self.is_within_preload_margin.get()
        {
            self.release_offscreen();
            return;
        }

        self.set_current_image_internal(None);
        self.set_failure_internal(None);
        let Some(token) = self.gate.begin_new() else {
            return;
        };
        self.set_is_loading_internal(true);
        self.set_state_internal(ImageLoadState::Loading);

        let delay_ms = self.debounce_delay_ms().max(0) as u64;
        if delay_ms > 0 {
            let weak: WeakRef<VirtualImage> = self.to_ref().downgrade();
            let token_for_timer = token.clone();
            let sub = DispatcherTimer::run_once(
                move || {
                    if let Some(this) = weak.upgrade() {
                        this.start_load_after_debounce(source.clone(), token_for_timer.clone());
                    }
                },
                Duration::from_millis(delay_ms),
                DispatcherPriority::NORMAL,
            );
            self.gate.set_debounce(&token, sub);
        } else {
            self.start_load_after_debounce(source, token);
        }
    }

    fn start_load_after_debounce(&self, source: String, token: RequestToken) {
        if self.disposed.get() || !self.gate.is_current(&token) {
            return;
        }
        if self.load_only_when_in_viewport()
            && self.has_viewport_observation.get()
            && !self.is_within_preload_margin.get()
        {
            self.release_offscreen();
            return;
        }

        let (decode_w, decode_h) = self.compute_target_decode_size();
        self.active_decode_width.set(decode_w);
        self.active_decode_height.set(decode_h);

        let priority = self.priority().unwrap_or(if self.is_strictly_visible.get() {
            ImageLoadPriority::High
        } else {
            ImageLoadPriority::Normal
        });
        let service = self
            .pipeline()
            .map(|r| r.service().clone())
            .unwrap_or_else(VirtualImagePipeline::default_pipeline);
        let request = ImageFetchRequest::new(source)
            .with_base_uri(self.base_uri())
            .with_decode_size(decode_w, decode_h)
            .with_priority(priority)
            .with_format_hint(self.format_hint());

        let weak: WeakRef<VirtualImage> = self.to_ref().downgrade();
        let token_for_task = token.clone();
        let ct = token.cancellation_token().clone();
        let task = Dispatcher::ui_thread().spawn_local(async move {
            let outcome = service.load(request, ct).await;
            let Some(this) = weak.upgrade() else {
                // Control dropped while loading: drop handle deterministically.
                drop(outcome);
                return;
            };
            if this.disposed.get() {
                drop(outcome);
                return;
            }
            match outcome {
                Err(err) if err.is_canceled() => {
                    if this.gate.try_complete(&token_for_task) {
                        this.set_is_loading_internal(false);
                        this.set_state_internal(ImageLoadState::Canceled);
                    }
                }
                Err(err) => {
                    if this.gate.try_commit_handle(&token_for_task, None) {
                        this.set_current_image_internal(None);
                        this.set_failure_internal(Some(err.to_string()));
                        this.set_state_internal(ImageLoadState::Failed);
                        if this.gate.try_complete(&token_for_task) {
                            this.set_is_loading_internal(false);
                        }
                    }
                }
                Ok(handle) => {
                    let display = handle.as_ref().and_then(|h| h.image());
                    if !this.gate.try_commit_handle(&token_for_task, handle) {
                        return;
                    }
                    if display.is_some() {
                        this.set_current_image_internal(display);
                        this.set_failure_internal(None);
                        this.set_state_internal(ImageLoadState::Loaded);
                    } else {
                        this.set_current_image_internal(None);
                        this.set_failure_internal(Some("image source returned no image".into()));
                        this.set_state_internal(ImageLoadState::Failed);
                    }
                    if this.gate.try_complete(&token_for_task) {
                        this.set_is_loading_internal(false);
                    }
                }
            }
        });
        self.gate.set_abort_handle(&token, task.abort_handle());
    }

    fn set_is_loading_internal(&self, value: bool) {
        let old = self.is_loading.replace(value);
        if old != value {
            self.raise_property_changed(
                Self::is_loading_property().as_property(),
                Some(&old),
                &value,
                BindingPriority::LocalValue,
                true,
            );
        }
    }

    fn set_state_internal(&self, value: ImageLoadState) {
        let old = self.state.replace(value);
        if old != value {
            self.raise_property_changed(
                Self::state_property().as_property(),
                Some(&old),
                &value,
                BindingPriority::LocalValue,
                true,
            );
        }
    }

    fn set_failure_internal(&self, value: Option<String>) {
        let old = std::mem::replace(&mut *self.failure.borrow_mut(), value.clone());
        if old != value {
            self.raise_property_changed(
                Self::failure_property().as_property(),
                Some(&old),
                &value,
                BindingPriority::LocalValue,
                true,
            );
        }
    }

    fn set_current_image_internal(&self, value: Option<Rc<dyn IImage>>) {
        let old = std::mem::replace(&mut *self.current_image.borrow_mut(), value.clone());
        let changed = match (&old, &value) {
            (None, None) => false,
            (Some(a), Some(b)) => !Rc::ptr_eq(a, b),
            _ => true,
        };
        if changed {
            self.raise_property_changed(
                Self::current_image_property().as_property(),
                Some(&old),
                &value,
                BindingPriority::LocalValue,
                true,
            );
            self.invalidate_measure();
            self.invalidate_visual();
        }
    }
}
