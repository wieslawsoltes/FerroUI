//! A slide that is only shown: in a list, in a preview or as a picture in an application.

use crate::session::PresentationSession;
use crate::surface::SlideSurface;
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::{BitmapCache, CacheMode};
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_properties, instantiate, FerroObjectImpl, FerroObjectImplExt, FerroProperty,
    FerroPropertyChangedEventArgs, Rect, Ref, Size, StyledElementImpl, StyledProperty, VisualImpl,
};
use ferroui_controls::{Control, ControlImpl};
use ferroui_presentation::model::SheetRef;
use ferroui_presentation::render::{LaidSheet, SlideRenderer};
use std::rc::Rc;

/// Shows one slide, as large as it fits into the control.
///
/// It is drawn by the compositor: a slide with many shapes that is drawn often, as in a list that
/// scrolls, can be kept as a picture with `IsCached`.
#[repr(C)]
pub struct SlideView {
    base: Control,
    surface: Ref<SlideSurface>,
}

ferro_class!(SlideView: Control);
ferroui_base::ferro_class_info!(SlideView {
    new: SlideView::new,
    markup: { namespace: "FerroUI.Controls" },
});
ferro_impl_classes!(SlideView: StyledElementImpl, InteractiveImpl, ControlImpl, InputElementImpl, VisualImpl);

ferro_properties! {
    impl SlideView {
        /// Defines the `IsCached` property: whether the slide is drawn once into a texture, and
        /// the texture is drawn until the slide or its size changes.
        pub fn is_cached_property() -> StyledProperty<bool> {
            FerroProperty::register::<SlideView, _>("IsCached", false)
        }
    }
}

impl FerroObjectImpl for SlideView {
    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);
        if change.property() == Self::is_cached_property().as_property() {
            let mode = this.is_cached().then(|| {
                let cache = BitmapCache::new();
                // While a list scrolls by parts of a pixel, its pictures stay sharp.
                cache.set_snaps_to_device_pixels(true);
                cache.upcast::<CacheMode>()
            });
            // Of the view, not of the surface in it: the texture has the size the slide is seen in.
            this.set_cache_mode(mode);
        }
    }
}

impl LayoutableImpl for SlideView {
    fn measure_override(this: &Self, available: Size) -> Size {
        let Some(sheet) = this.surface.sheet() else { return Size::default() };
        this.surface.measure(sheet.size);
        let scale = fit(sheet.size, available).unwrap_or(1.0);
        Size::new(sheet.size.width * scale, sheet.size.height * scale)
    }

    fn arrange_override(this: &Self, final_size: Size) -> Size {
        if let Some(sheet) = this.surface.sheet() {
            let scale = fit(sheet.size, final_size).unwrap_or(1.0);
            let (mut width, mut height) = (sheet.size.width * scale, sheet.size.height * scale);
            if final_size.width - width < 1.0 && final_size.height - height < 1.0 {
                // A picture that ends between two pixels would be smoothed each time it is drawn.
                (width, height) = (final_size.width, final_size.height);
            }
            this.surface.set_scales((width / sheet.size.width.max(1.0), height / sheet.size.height.max(1.0)));
            let place = Rect::new(
                ((final_size.width - width) / 2.0).max(0.0),
                ((final_size.height - height) / 2.0).max(0.0),
                sheet.size.width,
                sheet.size.height,
            );
            this.surface.arrange(place);
        }
        final_size
    }
}

/// How many times as large a slide is that just fits into an area, when the area has an end.
pub(crate) fn fit(slide: Size, area: Size) -> Option<f64> {
    let scale = (area.width / slide.width.max(1.0)).min(area.height / slide.height.max(1.0));
    (scale.is_finite() && scale > 0.0).then_some(scale)
}

impl SlideView {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self { base: Control::construct(), surface: SlideSurface::new() }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.surface.set_final(true);
        this.set_clip_to_bounds(true);
        this.visual_children().add(this.surface.clone().upcast());
        this.logical_children().add(this.surface.clone().upcast());
        this
    }

    pub fn is_cached(&self) -> bool {
        self.get_value(Self::is_cached_property())
    }

    pub fn set_is_cached(&self, value: bool) {
        self.set_value(Self::is_cached_property(), value);
    }

    /// Shows a slide that is laid out, without what its empty placeholders are for.
    pub fn show(&self, renderer: &Rc<SlideRenderer>, sheet: Option<&Rc<LaidSheet>>) {
        let size = self.surface.sheet().map(|sheet| sheet.size);
        self.surface.set_sheet(renderer, sheet);
        if size != sheet.map(|sheet| sheet.size) {
            self.invalidate_measure();
        }
    }

    /// Shows a sheet of a session as it is now.
    pub fn show_sheet(&self, session: &PresentationSession, view: SheetRef) {
        self.show(&session.renderer(), session.laid_at(view).as_ref());
    }

    /// The slide that is shown.
    pub fn sheet(&self) -> Option<Rc<LaidSheet>> {
        self.surface.sheet()
    }
}
