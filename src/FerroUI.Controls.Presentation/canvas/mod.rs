//! The sheet that is edited, with its handles, its caret and everything a pointer and a keyboard do
//! to it. It is the content of the scrolling area of a [`SlideEditor`](crate::SlideEditor).

mod caret;
mod chart;
mod crop;
mod dropper;
mod keyboard;
mod nodes;
mod overlay;
mod pointer;
mod target;
mod text_client;
mod tools;

pub(crate) use dropper::TakeColor;
pub(crate) use keyboard::platform_keys;
pub use nodes::NodeCommand;
pub use overlay::SlideOverlay;
pub(crate) use overlay::{brush, pen};
pub use tools::EditorTool;
pub(crate) use tools::{ink_shape, INK};

use crate::session::{PresentationSession, SessionChange};
use crate::show::ShowSurface;
use crate::surface::SlideSurface;
use caret::CaretView;
use ferroui_base::input::text_input::TextInputMethodClient;
use ferroui_base::input::{Cursor, InputElement, StandardCursorType};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::immutable::ImmutableTransform;
use ferroui_base::media::{DrawingContext, IBrush};
use ferroui_base::reactive::{Disposable, IDisposable, Subscription};
use ferroui_base::utilities::HandlerList;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Matrix, Point, Rect, Ref, RelativePoint, Size,
    StyledElementImpl, Vector, Visual, VisualImpl,
};
use ferroui_controls::automation::peers::AutomationPeer;
use ferroui_controls::{ControlImpl, Panel, PanelImpl};
use ferroui_presentation::edit::{Editor, TextPlace};
use ferroui_presentation::render::LaidSheet;
use pointer::Drag;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use text_client::SlideTextClient;

/// The space around the slide.
pub(crate) const MARGIN: f64 = 24.0;

/// The sheet of a session that is edited.
#[repr(C)]
pub struct SlideCanvas {
    base: Panel,
    surface: Ref<SlideSurface>,
    overlay: Ref<SlideOverlay>,
    caret: Ref<CaretView>,
    session: RefCell<Option<Rc<PresentationSession>>>,
    changes: RefCell<Option<Subscription>>,
    zoom: Cell<f64>,
    /// Where the top left corner of the sheet is.
    origin: Cell<Point>,
    /// The part of the sheet and around it that can be scrolled to.
    area: Cell<Rect>,
    tool: RefCell<EditorTool>,
    drag: RefCell<Drag>,
    /// The points of a freeform that is drawn with single clicks.
    points: RefCell<Vec<Point>>,
    /// Where the pointer is, on the sheet.
    pointer: Cell<Option<Point>>,
    /// The slide that a color is taken from.
    pixels: RefCell<Option<dropper::Pixels>>,
    /// The picture that is cropped.
    cropped: Cell<Option<u32>>,
    /// The shape whose points are edited.
    nodes: nodes::NodeState,
    client: RefCell<Option<Rc<SlideTextClient>>>,
    /// Whether text of an input method that is not finished is in the document.
    composing: Cell<bool>,
    is_read_only: Cell<bool>,
    cursor: Cell<Option<StandardCursorType>>,
    tool_handlers: Rc<HandlerList<dyn Fn()>>,
    change_handlers: Rc<HandlerList<dyn Fn(SessionChange)>>,
    /// What is asked for with the right button, and where.
    #[allow(clippy::type_complexity)]
    menu_handler: RefCell<Option<Rc<dyn Fn(Point)>>>,
    /// The pointer is at another place of the sheet.
    pointer_handler: RefCell<Option<Rc<dyn Fn()>>>,
    /// A double click on something whose text is not edited with it, such as a picture.
    #[allow(clippy::type_complexity)]
    open_handler: RefCell<Option<Rc<dyn Fn(u32)>>>,
    /// Shows the comment whose mark was clicked.
    #[allow(clippy::type_complexity)]
    comment_handler: RefCell<Option<Rc<dyn Fn(&str)>>>,
    /// What plays over the sheet.
    preview: RefCell<Option<Ref<ShowSurface>>>,
}

ferro_class!(SlideCanvas: Panel);
ferroui_base::ferro_class_info!(SlideCanvas {
    new: SlideCanvas::new,
    markup: { namespace: "FerroUI.Controls" },
});
ferro_impl_classes!(SlideCanvas: StyledElementImpl, InteractiveImpl, PanelImpl, FerroObjectImpl);

#[ferroui_base::ferro_override]
impl ControlImpl for SlideCanvas {
    fn on_create_automation_peer(this: &Self) -> Ref<AutomationPeer> {
        crate::automation::canvas_peer(this)
    }
}

impl VisualImpl for SlideCanvas {
    fn render(this: &Self, context: &mut DrawingContext) {
        // All of it can be clicked, and the sheet has an edge on a background of its color.
        let bounds = Rect::from_size(this.bounds().size());
        let clear: Rc<dyn IBrush> = overlay::brush(0x00FF_FFFF);
        context.draw_rectangle(Some(&clear), None, bounds, 0.0, 0.0, &Default::default());
        if let Some(sheet) = this.surface.sheet() {
            let paper = this.to_canvas_rect(Rect::from_size(sheet.size));
            for (grow, color) in [(3.0, 0x0C00_0000), (2.0, 0x1400_0000), (1.0, 0x3000_0000)] {
                let shadow: Rc<dyn IBrush> = overlay::brush(color);
                context.draw_rectangle(Some(&shadow), None, paper.inflate(grow), grow, grow, &Default::default());
            }
        }
    }
}

impl LayoutableImpl for SlideCanvas {
    fn measure_override(this: &Self, _available: Size) -> Size {
        let area = this.scroll_area();
        this.area.set(area);
        this.surface.measure(Size::INFINITY);
        let zoom = this.zoom.get();
        let size = Size::new(area.width * zoom + 2.0 * MARGIN, area.height * zoom + 2.0 * MARGIN);
        this.overlay.measure(size);
        this.caret.measure(Size::INFINITY);
        if let Some(preview) = &*this.preview.borrow() {
            preview.measure(Size::INFINITY);
        }
        size
    }

    fn arrange_override(this: &Self, final_size: Size) -> Size {
        let (area, zoom) = (this.area.get(), this.zoom.get());
        let free = |length: f64, room: f64| ((room - length * zoom) / 2.0).max(MARGIN);
        let origin = Point::new(
            (free(area.width, final_size.width) - area.x * zoom).round(),
            (free(area.height, final_size.height) - area.y * zoom).round(),
        );
        let is_moved = this.origin.replace(origin) != origin;
        let size = this.surface.sheet().map_or(Size::default(), |sheet| sheet.size);
        this.surface.arrange(Rect::new(origin.x, origin.y, size.width, size.height));
        this.overlay.arrange(Rect::from_size(final_size));
        this.caret.arrange(Rect::from_size(final_size));
        if let Some(preview) = &*this.preview.borrow() {
            preview.arrange(Rect::new(origin.x, origin.y, size.width, size.height));
            preview.set_render_transform(Some(Rc::new(ImmutableTransform::new(Matrix::create_scale(zoom, zoom)))));
        }
        if is_moved {
            this.invalidate_visual();
            this.overlay.invalidate_visual();
            this.update_caret(false);
        }
        final_size
    }
}

impl SlideCanvas {
    fn static_constructor() {
        InputElement::focusable_property().override_default_value::<SlideCanvas>(true);
        Visual::clip_to_bounds_property().override_default_value::<SlideCanvas>(false);
        InputElement::text_input_method_client_requested_event()
            .add_class_handler::<SlideCanvas>(|canvas, e| {
                if canvas.can_type() {
                    let client = canvas.client.borrow().clone();
                    e.set_client(client.map(|client| client as Rc<dyn TextInputMethodClient>));
                }
            })
            .detach();
        canvas_drop::register();
    }

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Panel::construct(),
            surface: SlideSurface::new(),
            overlay: SlideOverlay::new(),
            caret: CaretView::new(),
            session: RefCell::default(),
            changes: RefCell::default(),
            zoom: Cell::new(1.0),
            origin: Cell::default(),
            area: Cell::default(),
            tool: RefCell::new(EditorTool::Select),
            drag: RefCell::new(Drag::None),
            points: RefCell::default(),
            pointer: Cell::new(None),
            pixels: RefCell::default(),
            cropped: Cell::new(None),
            nodes: Default::default(),
            client: RefCell::default(),
            composing: Cell::new(false),
            is_read_only: Cell::new(false),
            cursor: Cell::new(None),
            tool_handlers: Rc::new(HandlerList::new()),
            change_handlers: Rc::new(HandlerList::new()),
            menu_handler: RefCell::default(),
            pointer_handler: RefCell::default(),
            open_handler: RefCell::default(),
            comment_handler: RefCell::default(),
            preview: RefCell::default(),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.overlay.set_canvas(&this);
        let children = this.children();
        children.add(this.surface.clone());
        children.add(this.overlay.clone());
        children.add(this.caret.clone());
        *this.client.borrow_mut() = Some(SlideTextClient::new(this.downgrade()));
        ferroui_base::input::DragDrop::set_allow_drop(&this, true);
        this
    }

    pub fn session(&self) -> Option<Rc<PresentationSession>> {
        self.session.borrow().clone()
    }

    /// Edits the presentation of a session.
    pub fn set_session(&self, session: Option<&Rc<PresentationSession>>) {
        *self.changes.borrow_mut() = None;
        *self.session.borrow_mut() = session.cloned();
        if let Some(session) = session {
            let weak = self.to_ref().downgrade();
            *self.changes.borrow_mut() = Some(session.changed(move |change| {
                if let Some(this) = weak.upgrade() {
                    this.on_changed(change);
                }
            }));
        }
        self.on_changed(SessionChange { view: true, document: true, selection: true, ..SessionChange::default() });
    }

    fn on_changed(&self, change: SessionChange) {
        if change.document || change.view || !self.is_picking_color() {
            self.forget_pixels();
        }
        if change.view || change.reset {
            self.cropped.set(None);
            self.leave_points();
            self.points.borrow_mut().clear();
            *self.drag.borrow_mut() = Drag::None;
            self.composing.set(false);
        }
        if change.selection {
            let selected = self.read(|editor| editor.selection().single()).flatten();
            if self.cropped.get().is_some() && self.cropped.get() != selected {
                self.cropped.set(None);
            }
            if self.edited_points().is_some_and(|shape| Some(shape) != selected) {
                self.leave_points();
            }
        }
        self.refresh();
        if change.selection || change.document {
            self.update_caret(true);
            self.notify_text_client(change);
        }
        self.update_cursor();
        crate::automation::refresh(self);
        for (_, handler) in self.change_handlers.snapshot().iter() {
            handler(change);
        }
    }

    /// Calls a handler when what the canvas shows is another, also after it got another session, until
    /// the result is dropped.
    pub(crate) fn changed(&self, handler: Rc<dyn Fn(SessionChange)>) -> Rc<dyn IDisposable> {
        let handlers = Rc::clone(&self.change_handlers);
        let token = handlers.add(handler);
        Disposable::create(move || {
            handlers.remove(token);
        })
    }

    /// Shows the sheet as it is now.
    fn refresh(&self) {
        let Some(session) = self.session() else {
            return;
        };
        let colors = session.view_options().colors;
        let (renderer, laid) = session.read(|editor| {
            let laid = editor.laid_in(editor.view(), colors).unwrap_or_else(|| editor.laid());
            (Rc::clone(editor.renderer()), laid)
        });
        let size = self.surface.sheet().map(|sheet| sheet.size);
        self.surface.set_sheet(&renderer, Some(&laid));
        if size != Some(laid.size) {
            self.invalidate_visual();
        }
        // The area stays while something is dragged, or it would move away under the pointer.
        let is_dragging = session.read(Editor::is_in_gesture);
        if size != Some(laid.size) || !is_dragging && self.scroll_area() != self.area.get() {
            self.invalidate_measure();
        }
        self.overlay.invalidate_visual();
    }

    fn read<T>(&self, read: impl FnOnce(&Editor) -> T) -> Option<T> {
        self.session().map(|session| session.read(read))
    }

    fn edit<T>(&self, edit: impl FnOnce(&mut Editor) -> T) -> Option<T> {
        self.session().map(|session| session.edit(edit))
    }

    pub(crate) fn laid(&self) -> Option<Rc<LaidSheet>> {
        self.surface.sheet()
    }

    /// The sheet with all shapes that are outside of it.
    fn scroll_area(&self) -> Rect {
        let Some(sheet) = self.surface.sheet() else { return Rect::default() };
        let paper = Rect::from_size(sheet.size);
        // Shapes that are very far away stay there.
        let limit = paper.inflate(paper.width.max(paper.height));
        let shapes = sheet.shapes.iter().map(|laid| laid.bounds());
        shapes.filter(|bounds| bounds.intersects(limit)).fold(paper, |area, bounds| area.union(bounds.intersect(limit)))
    }

    /// Shows something in place of the slide, such as its animations, until there is nothing again.
    pub(crate) fn set_preview(&self, preview: Option<&Ref<ShowSurface>>) {
        let children = self.children();
        if let Some(old) = self.preview.replace(preview.cloned()) {
            children.remove(old);
        }
        if let Some(preview) = preview {
            preview.set_clip_to_bounds(true);
            preview.set_render_transform_origin(RelativePoint::TOP_LEFT);
            children.add(preview.clone());
        }
        // What is selected is not part of it.
        let opacity = if preview.is_some() { 0.0 } else { 1.0 };
        self.surface.set_opacity(opacity);
        self.overlay.set_opacity(opacity);
        self.caret.set_opacity(opacity);
        self.invalidate_measure();
    }

    pub fn zoom(&self) -> f64 {
        self.zoom.get()
    }

    pub(crate) fn set_zoom(&self, zoom: f64) {
        if self.zoom.replace(zoom) != zoom {
            self.surface.set_scale(zoom);
            self.invalidate_measure();
            self.invalidate_visual();
            self.overlay.invalidate_visual();
            self.update_caret(false);
        }
    }

    /// Where the top left corner of the sheet is in the control.
    pub fn origin(&self) -> Point {
        self.origin.get()
    }

    /// From the control to the sheet.
    pub fn to_sheet(&self, point: Point) -> Point {
        let (origin, zoom) = (self.origin.get(), self.zoom.get());
        Point::new((point.x - origin.x) / zoom, (point.y - origin.y) / zoom)
    }

    /// From the sheet to the control.
    pub fn to_canvas(&self, point: Point) -> Point {
        let (origin, zoom) = (self.origin.get(), self.zoom.get());
        Point::new(origin.x + point.x * zoom, origin.y + point.y * zoom)
    }

    pub(crate) fn to_canvas_rect(&self, rect: Rect) -> Rect {
        let corner = self.to_canvas(rect.position());
        Rect::new(corner.x, corner.y, rect.width * self.zoom.get(), rect.height * self.zoom.get())
    }

    /// Whether the sheet is only shown.
    pub fn is_read_only(&self) -> bool {
        self.is_read_only.get()
    }

    pub fn set_is_read_only(&self, value: bool) {
        self.is_read_only.set(value);
        self.overlay.invalidate_visual();
    }

    /// The overlay with the handles, for the tests.
    pub fn overlay(&self) -> &Ref<SlideOverlay> {
        &self.overlay
    }

    pub fn surface(&self) -> &Ref<SlideSurface> {
        &self.surface
    }

    pub(crate) fn set_menu_handler(&self, handler: Option<Rc<dyn Fn(Point)>>) {
        *self.menu_handler.borrow_mut() = handler;
    }

    pub(crate) fn set_pointer_handler(&self, handler: Option<Rc<dyn Fn()>>) {
        *self.pointer_handler.borrow_mut() = handler;
    }

    /// Where the pointer is, on the sheet.
    pub(crate) fn pointer_on_sheet(&self) -> Option<Point> {
        self.pointer.get()
    }

    fn set_pointer(&self, point: Option<Point>) {
        if self.pointer.replace(point) != point {
            let handler = self.pointer_handler.borrow().clone();
            if let Some(handler) = handler {
                handler();
            }
        }
    }

    pub(crate) fn set_open_handler(&self, handler: Option<Rc<dyn Fn(u32)>>) {
        *self.open_handler.borrow_mut() = handler;
    }

    #[allow(clippy::type_complexity)]
    pub(crate) fn set_comment_handler(&self, handler: Option<Rc<dyn Fn(&str)>>) {
        *self.comment_handler.borrow_mut() = handler;
    }

    /// Scrolls so that a part of the sheet is seen.
    pub fn show_area(&self, area: Rect) {
        self.bring_into_view_rect(self.to_canvas_rect(area).inflate(8.0));
    }

    /// Scrolls so that the selected shapes are seen.
    pub fn show_selection(&self) {
        let Some(laid) = self.laid() else { return };
        let bounds = self.read(|editor| {
            let shapes = editor.selection().shapes.iter().filter_map(|id| laid.shape(*id)).map(|laid| laid.bounds());
            shapes.reduce(|one, two| one.union(two))
        });
        if let Some(bounds) = bounds.flatten() {
            self.show_area(bounds);
        }
    }

    /// The text that gets what is typed.
    fn text_place(&self) -> Option<TextPlace> {
        self.read(|editor| editor.selection().text_place()).flatten()
    }

    /// Whether typing does something: in a text, or with a shape selected that can have one.
    fn can_type(&self) -> bool {
        !self.is_read_only.get() && self.read(|editor| editor.selection().single().is_some()).unwrap_or(false)
    }

    fn set_cursor_type(&self, cursor: StandardCursorType) {
        if self.cursor.replace(Some(cursor)) != Some(cursor) {
            self.set_cursor(Some(Cursor::new(cursor)));
        }
    }

    /// The distance on the sheet of a number of pixels on the screen.
    fn on_sheet(&self, pixels: f64) -> f64 {
        pixels / self.zoom.get()
    }

    fn move_by(vector: Vector) -> (i64, i64) {
        use ferroui_openxml::units::pixels_to_emu;
        (pixels_to_emu(vector.x), pixels_to_emu(vector.y))
    }
}

/// Files and shapes that are dropped on the sheet.
mod canvas_drop {
    use super::SlideCanvas;
    use ferroui_base::input::{DragDrop, DragDropEffects};

    pub(super) fn register() {
        DragDrop::drag_over_event()
            .add_class_handler::<SlideCanvas>(|canvas, e| {
                if canvas.accepts(e) {
                    e.set_drag_effects(DragDropEffects::COPY);
                } else {
                    e.set_drag_effects(DragDropEffects::NONE);
                }
                e.set_handled(true);
            })
            .detach();
        DragDrop::drop_event()
            .add_class_handler::<SlideCanvas>(|canvas, e| {
                if canvas.accepts(e) {
                    canvas.drop_data(e);
                    e.set_handled(true);
                }
            })
            .detach();
    }
}
