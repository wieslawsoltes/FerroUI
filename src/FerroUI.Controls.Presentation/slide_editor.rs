//! The control that edits a sheet: the canvas in a scrolling area that zooms, with its rulers.

use crate::canvas::{SlideCanvas, MARGIN};
use crate::ruler::SlideRuler;
use crate::session::{PresentationSession, SessionChange};
use ferroui_base::input::gesture_recognizers::{GestureRecognizer, PinchGestureRecognizer};
use ferroui_base::input::{
    InputElement, InputElementImpl, InputElementImplExt, KeyModifiers, PinchEventArgs, PointerDeltaEventArgs,
    PointerWheelEventArgs,
};
use ferroui_base::interactivity::{InteractiveImpl, RoutingStrategies};
use ferroui_base::layout::{LayoutableImpl, Orientation};
use ferroui_base::reactive::Subscription;
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_properties, instantiate, FerroObjectImpl, FerroObjectImplExt, FerroProperty,
    FerroPropertyChangedEventArgs, Point, Ref, Size, StyledElementImpl, StyledProperty, Vector, VisualImpl,
};
use ferroui_controls::primitives::{
    TemplateAppliedEventArgs, TemplatedControl, TemplatedControlImpl, TemplatedControlImplExt,
};
use ferroui_controls::{ControlImpl, ScrollViewer};
use ferroui_presentation::model::SheetRef;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The smallest and the largest zoom factor, which are those of PowerPoint.
pub const MIN_ZOOM_FACTOR: f64 = 0.1;
pub const MAX_ZOOM_FACTOR: f64 = 4.0;
/// What one notch of the wheel with Control held multiplies the zoom by.
const WHEEL_ZOOM_STEP: f64 = 1.1;

#[derive(Default)]
struct Parts {
    scroll_viewer: Option<Ref<ScrollViewer>>,
    horizontal: Option<Ref<SlideRuler>>,
    vertical: Option<Ref<SlideRuler>>,
}

/// Edits the sheet of a [`PresentationSession`]: a slide, its notes, a layout or a master.
///
/// Control and the wheel zoom at the pointer, and the wheel alone goes to the next slide where
/// there is nothing more to scroll.
#[repr(C)]
pub struct SlideEditor {
    base: TemplatedControl,
    canvas: Ref<SlideCanvas>,
    parts: RefCell<Parts>,
    changes: RefCell<Option<Subscription>>,
    /// What is left of the wheel for the next slide.
    wheel: Cell<f64>,
    /// The zoom two fingers began with.
    pinch: Cell<Option<f64>>,
    is_fitting: Cell<bool>,
}

ferro_class!(SlideEditor: TemplatedControl);
ferroui_base::ferro_class_info!(SlideEditor {
    new: SlideEditor::new,
    markup: {
        namespace: "FerroUI.Controls",
        attributes: [
            TemplatePart("PART_ScrollViewer", type(Ref<ScrollViewer>)),
            TemplatePart("PART_HorizontalRuler", type(Ref<SlideRuler>)),
            TemplatePart("PART_VerticalRuler", type(Ref<SlideRuler>)),
        ],
    },
});
ferro_impl_classes!(SlideEditor: StyledElementImpl, InteractiveImpl, LayoutableImpl, VisualImpl, ControlImpl);

ferro_properties! {
    impl SlideEditor {
        /// The size of the sheet on the screen; 1 is its real size.
        pub fn zoom_factor_property() -> StyledProperty<f64> {
            FerroProperty::register::<SlideEditor, _>("ZoomFactor", 1.0)
        }

        /// Whether the zoom follows the size of the control, so that all of the sheet is seen.
        /// A zoom by hand turns it off.
        pub fn is_zoom_to_fit_property() -> StyledProperty<bool> {
            FerroProperty::register::<SlideEditor, _>("IsZoomToFit", true)
        }

        /// Whether the sheet can be looked at and copied from, but not changed.
        pub fn is_read_only_property() -> StyledProperty<bool> {
            FerroProperty::register::<SlideEditor, _>("IsReadOnly", false)
        }

        /// Whether the rulers have centimeters in place of inches.
        pub fn is_metric_property() -> StyledProperty<bool> {
            FerroProperty::register::<SlideEditor, _>("IsMetric", false)
        }
    }
}

impl FerroObjectImpl for SlideEditor {
    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);
        let property = change.property();
        if property == Self::zoom_factor_property().as_property() {
            if !this.is_fitting.get() {
                this.set_is_zoom_to_fit(false);
            }
            this.canvas.set_zoom(this.zoom_factor());
            this.invalidate_rulers();
        } else if property == Self::is_zoom_to_fit_property().as_property() {
            this.fit();
        } else if property == Self::is_read_only_property().as_property() {
            this.canvas.set_is_read_only(this.is_read_only());
        } else if property == Self::is_metric_property().as_property() {
            this.invalidate_rulers();
        }
    }
}

impl TemplatedControlImpl for SlideEditor {
    fn on_apply_template(this: &Self, e: &TemplateAppliedEventArgs) {
        Self::parent_on_apply_template(this, e);
        if let Some(old) = this.parts.borrow_mut().scroll_viewer.take() {
            old.set_content(None);
        }
        let parts = Parts {
            scroll_viewer: e.name_scope().find_as::<ScrollViewer>("PART_ScrollViewer"),
            horizontal: e.name_scope().find_as::<SlideRuler>("PART_HorizontalRuler"),
            vertical: e.name_scope().find_as::<SlideRuler>("PART_VerticalRuler"),
        };
        if let Some(viewer) = &parts.scroll_viewer {
            viewer.set_content(Some(Rc::new(this.canvas.clone())));
            let weak = this.to_ref().downgrade();
            viewer.scroll_changed(move |_, e| {
                if let Some(this) = weak.upgrade() {
                    if e.viewport_delta() != Vector::default() {
                        this.fit();
                    }
                    this.invalidate_rulers();
                }
            });
        }
        let editor = this.to_ref();
        for (ruler, orientation) in
            [(&parts.horizontal, Orientation::Horizontal), (&parts.vertical, Orientation::Vertical)]
        {
            if let Some(ruler) = ruler {
                ruler.attach(&editor, orientation);
            }
        }
        *this.parts.borrow_mut() = parts;
        this.update_rulers();
        this.fit();
    }
}

impl InputElementImpl for SlideEditor {
    fn on_pointer_wheel_changed(this: &Self, e: &PointerWheelEventArgs) {
        // The scrolling area did not use it: there is nothing more to scroll.
        let delta = e.delta().y;
        if delta != 0.0 && !e.key_modifiers().intersects(KeyModifiers::CONTROL | KeyModifiers::META) {
            let wheel = this.wheel.get();
            let wheel = if wheel.signum() == delta.signum() { wheel + delta } else { delta };
            if wheel.abs() >= 1.0 {
                this.wheel.set(0.0);
                this.show_next_slide(wheel < 0.0);
            } else {
                this.wheel.set(wheel);
            }
            e.set_handled(true);
        }
        Self::parent_on_pointer_wheel_changed(this, e);
    }
}

impl SlideEditor {
    fn static_constructor() {
        // Before the scrolling area has it.
        InputElement::pointer_wheel_changed_event()
            .add_class_handler_with::<SlideEditor>(
                |this, e| {
                    let is_zoom = e.key_modifiers().intersects(KeyModifiers::CONTROL | KeyModifiers::META);
                    if is_zoom && e.delta().y != 0.0 {
                        this.zoom_at(WHEEL_ZOOM_STEP.powf(e.delta().y), e.get_position(Some(&this.canvas)));
                        e.set_handled(true);
                    }
                },
                RoutingStrategies::TUNNEL,
                false,
            )
            .detach();
        InputElement::pointer_touch_pad_gesture_magnify_event()
            .add_class_handler::<SlideEditor>(|this, e: &PointerDeltaEventArgs| {
                this.zoom_at((1.0 + e.delta().x + e.delta().y).clamp(0.5, 2.0), e.get_position(Some(&this.canvas)));
                e.set_handled(true);
            })
            .detach();
        InputElement::pinch_event()
            .add_class_handler::<SlideEditor>(|this, e: &PinchEventArgs| {
                let start = this.pinch.get().unwrap_or_else(|| {
                    // What the first finger began is not meant.
                    this.canvas.cancel_drag();
                    this.zoom_factor()
                });
                this.pinch.set(Some(start));
                if let Some(at) = this.translate_point(e.scale_origin(), &this.canvas) {
                    this.zoom_at(start * e.scale() / this.zoom_factor(), at);
                }
                e.set_handled(true);
            })
            .detach();
        InputElement::pinch_ended_event().add_class_handler::<SlideEditor>(|this, _| this.pinch.set(None)).detach();
    }

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: TemplatedControl::construct(),
            canvas: SlideCanvas::new(),
            parts: RefCell::default(),
            changes: RefCell::default(),
            wheel: Cell::new(0.0),
            pinch: Cell::new(None),
            is_fitting: Cell::new(false),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.gesture_recognizers().add(PinchGestureRecognizer::new().upcast::<GestureRecognizer>());
        let weak = this.downgrade();
        this.canvas.set_pointer_handler(Some(Rc::new(move || {
            if let Some(this) = weak.upgrade() {
                this.invalidate_rulers();
            }
        })));
        this
    }

    /// The part that is edited, with its tools.
    pub fn canvas(&self) -> &Ref<SlideCanvas> {
        &self.canvas
    }

    pub fn session(&self) -> Option<Rc<PresentationSession>> {
        self.canvas.session()
    }

    /// Edits the presentation of a session, or nothing.
    pub fn set_session(&self, session: Option<&Rc<PresentationSession>>) {
        *self.changes.borrow_mut() = None;
        self.canvas.set_session(session);
        if let Some(session) = session {
            let weak = self.to_ref().downgrade();
            *self.changes.borrow_mut() = Some(session.changed(move |change| {
                if let Some(this) = weak.upgrade() {
                    this.on_changed(change);
                }
            }));
        }
        self.on_changed(SessionChange { view: true, options: true, document: true, ..SessionChange::default() });
    }

    fn on_changed(&self, change: SessionChange) {
        if change.options {
            self.update_rulers();
        }
        if change.view || change.reset {
            self.fit();
            if let Some(viewer) = self.scroll_viewer() {
                viewer.set_offset(self.centered());
            }
        } else if change.document {
            // The size of the slides can be another one.
            self.fit();
        }
        self.invalidate_rulers();
    }

    pub fn zoom_factor(&self) -> f64 {
        self.get_value(Self::zoom_factor_property()).clamp(MIN_ZOOM_FACTOR, MAX_ZOOM_FACTOR)
    }

    pub fn set_zoom_factor(&self, value: f64) {
        self.set_value(Self::zoom_factor_property(), value.clamp(MIN_ZOOM_FACTOR, MAX_ZOOM_FACTOR));
    }

    pub fn is_zoom_to_fit(&self) -> bool {
        self.get_value(Self::is_zoom_to_fit_property())
    }

    pub fn set_is_zoom_to_fit(&self, value: bool) {
        self.set_value(Self::is_zoom_to_fit_property(), value);
    }

    pub fn is_read_only(&self) -> bool {
        self.get_value(Self::is_read_only_property())
    }

    pub fn set_is_read_only(&self, value: bool) {
        self.set_value(Self::is_read_only_property(), value);
    }

    pub fn is_metric(&self) -> bool {
        self.get_value(Self::is_metric_property())
    }

    pub fn set_is_metric(&self, value: bool) {
        self.set_value(Self::is_metric_property(), value);
    }

    fn scroll_viewer(&self) -> Option<Ref<ScrollViewer>> {
        self.parts.borrow().scroll_viewer.clone()
    }

    /// Zooms so that a point of the canvas stays where it is.
    pub(crate) fn zoom_at(&self, factor: f64, point: Point) {
        let on_sheet = self.canvas.to_sheet(point);
        let offset = self.scroll_viewer().map_or(Vector::default(), |viewer| viewer.offset());
        self.set_zoom_factor(self.zoom_factor() * factor);
        let Some(viewer) = self.scroll_viewer() else { return };
        // The size of the content has to be known for the new offset.
        self.update_layout();
        let moved = self.canvas.to_canvas(on_sheet);
        let new = Vector::new(offset.x + moved.x - point.x, offset.y + moved.y - point.y);
        let (extent, view) = (viewer.extent(), viewer.viewport());
        let limited = |value: f64, extent: f64, view: f64| value.clamp(0.0, (extent - view).max(0.0));
        viewer.set_offset(Vector::new(
            limited(new.x, extent.width, view.width),
            limited(new.y, extent.height, view.height),
        ));
    }

    /// Zooms around the middle of what is seen.
    pub fn zoom_by(&self, factor: f64) {
        let middle = self.scroll_viewer().map_or(Point::default(), |viewer| {
            let (offset, view) = (viewer.offset(), viewer.viewport());
            Point::new(offset.x + view.width / 2.0, offset.y + view.height / 2.0)
        });
        self.zoom_at(factor, middle);
    }

    /// Shows all of the sheet when the zoom follows the size of the control.
    fn fit(&self) {
        if !self.is_zoom_to_fit() || self.is_fitting.get() {
            return;
        }
        let Some(viewer) = self.scroll_viewer() else { return };
        let (view, Some(laid)) = (viewer.viewport(), self.canvas.laid()) else { return };
        let Some(zoom) = fitting(view, laid.size) else { return };
        self.is_fitting.set(true);
        self.set_zoom_factor(zoom);
        self.is_fitting.set(false);
    }

    /// The offset at which the sheet is in the middle, when things beside it make the area larger.
    fn centered(&self) -> Vector {
        let Some((viewer, laid)) = self.scroll_viewer().zip(self.canvas.laid()) else { return Vector::default() };
        self.update_layout();
        let view = viewer.viewport();
        let middle = self.canvas.to_canvas(Point::new(laid.size.width / 2.0, laid.size.height / 2.0));
        let limited = |value: f64, extent: f64, view: f64| value.clamp(0.0, (extent - view).max(0.0));
        Vector::new(
            limited(middle.x - view.width / 2.0, viewer.extent().width, view.width),
            limited(middle.y - view.height / 2.0, viewer.extent().height, view.height),
        )
    }

    /// From the sheet to the part of the control that is seen.
    pub(crate) fn to_viewport(&self, point: Point) -> Point {
        let offset = self.scroll_viewer().map_or(Vector::default(), |viewer| viewer.offset());
        let point = self.canvas.to_canvas(point);
        Point::new(point.x - offset.x, point.y - offset.y)
    }

    fn invalidate_rulers(&self) {
        let parts = self.parts.borrow();
        for ruler in parts.horizontal.iter().chain(&parts.vertical).filter(|ruler| ruler.is_visible()) {
            ruler.invalidate_visual();
        }
    }

    fn update_rulers(&self) {
        let is_shown = self.session().is_some_and(|session| session.view_options().shows_rulers);
        let parts = self.parts.borrow();
        for ruler in parts.horizontal.iter().chain(&parts.vertical) {
            ruler.set_is_visible(is_shown);
        }
    }

    /// Goes to the next slide or to the one before, or to the next layout of a master.
    pub fn show_next_slide(&self, forward: bool) -> bool {
        let Some(session) = self.session() else { return false };
        session.edit(|editor| {
            let views: Vec<SheetRef> = match editor.view() {
                SheetRef::Slide(_) => (0..editor.document().slide_count()).map(SheetRef::Slide).collect(),
                SheetRef::Notes(_) => (0..editor.document().slide_count()).map(SheetRef::Notes).collect(),
                SheetRef::Master(_) | SheetRef::Layout(..) => editor.document().master_views(),
                _ => return false,
            };
            let Some(place) = views.iter().position(|view| *view == editor.view()) else { return false };
            let next = if forward { place + 1 } else { place.wrapping_sub(1) };
            let Some(view) = views.get(next) else { return false };
            editor.set_view(*view);
            true
        })
    }
}

/// The zoom that shows a sheet of a size in a viewport.
fn fitting(view: Size, sheet: Size) -> Option<f64> {
    let (width, height) = (view.width - 2.0 * MARGIN, view.height - 2.0 * MARGIN);
    if width < 16.0 || height < 16.0 || sheet.width <= 0.0 || sheet.height <= 0.0 {
        return None;
    }
    // A little less than all, or a scroll bar would take some of it.
    let zoom = (width / sheet.width).min(height / sheet.height) * 0.9999;
    Some(zoom.clamp(MIN_ZOOM_FACTOR, MAX_ZOOM_FACTOR))
}
