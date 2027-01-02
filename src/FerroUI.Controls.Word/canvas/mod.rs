//! The pages that are edited with the pointer and the keyboard.
//!
//! The canvas scrolls inside of a scrolling area. It has controls only for the pages that are
//! seen, each at its own place, so a document of thousands of pages costs as much as one of five.

mod caret;
mod chart;
mod controls;
mod diagram;
mod draw_table;
mod equation;
mod forms;
mod ink;
mod keyboard;
mod marks;
mod members;
mod motion;
mod objects;
mod outline;
mod overlay;
mod page;
mod pointer;
mod table_marks;
mod tables;
mod target;
mod text_client;
mod tips;
mod tools;
mod touch;
mod view;

use crate::commands::WordCommand;
use crate::session::{PageFlow, SessionChange, WordSession, WordView};
use caret::CaretView;
use ferroui_base::input::text_input::TextInputMethodClient;
use ferroui_base::input::{Cursor, InputElement, StandardCursorType};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::{DrawingContext, IBrush};
use ferroui_base::reactive::{Disposable, Subscription};
use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
use ferroui_base::utilities::HandlerList;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Point, Rect, Ref, Size,
    StyledElementImpl, Visual, VisualImpl, VisualImplExt, VisualTreeAttachmentEventArgs,
};
use ferroui_controls::automation::peers::AutomationPeer;
use ferroui_controls::{ControlImpl, Panel, PanelImpl, TopLevel};
use ferroui_word_layout::{PaintOptions, Pale, Reach};
use ferroui_word_model::edit::{Editor, PlacedControl, PlacedForm};
use ferroui_word_model::{StoryKind, TextRange};
pub use ink::WordPen;
pub(crate) use keyboard::platform_keys;
pub use motion::Motion;
pub(crate) use objects::Arrangement;
pub use overlay::WordOverlay;
pub(crate) use overlay::{brush, draw_symbol, pen};
pub use page::PageView;
use pointer::Drag;
use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;
use text_client::WordTextClient;
pub use tools::WordTool;

/// The space around the pages.
pub(crate) const MARGIN: f64 = 24.0;
/// The space between two pages.
const GAP: f64 = 14.0;
/// How long pages that were not asked for before are made while the user waits.
const PATIENCE: Duration = Duration::from_millis(60);
/// How long after the last step of a zoom the pages are recorded at the new scale.
const SETTLE: Duration = Duration::from_millis(90);

type MenuHandler = Rc<dyn Fn(Point)>;
type LinkHandler = Rc<dyn Fn(&str)>;
type SelectingHandler = Rc<dyn Fn(Selecting)>;

/// What happens to a selection that is made with the pointer. Points are in the control.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Selecting {
    /// The button was released.
    Done(Point),
    /// The pointer goes on without a button.
    Moved(Point),
    /// Something else is done.
    Ended,
    /// The pages lost the focus.
    Left,
}
type RequestHandler = Rc<dyn Fn(WordCommand) -> bool>;
type ControlHandler = Rc<dyn Fn(Rect, Choices<'_>)>;

/// What can be chosen from at the caret.
pub(crate) enum Choices<'a> {
    Control(&'a PlacedControl),
    Form(&'a PlacedForm),
}

/// The pages of a session.
#[repr(C)]
pub struct WordCanvas {
    base: Panel,
    overlay: Ref<WordOverlay>,
    caret: Ref<CaretView>,
    /// The pages that have a control.
    views: RefCell<Vec<Ref<PageView>>>,
    session: RefCell<Option<Rc<WordSession>>>,
    changes: RefCell<Option<Subscription>>,
    viewport_changes: RefCell<Option<Subscription>>,
    zoom: Cell<f64>,
    /// The zoom the pages are recorded for.
    sharp: Cell<f64>,
    settling: RefCell<Option<Subscription>>,
    /// Where each page is; the middle of the canvas is at 0.
    places: RefCell<Vec<Rect>>,
    /// The places are others than those that were arranged last.
    is_replaced: Cell<bool>,
    /// The middle of the canvas.
    middle: Cell<f64>,
    viewport: Cell<Rect>,
    /// The page the caret is on.
    focus_page: Cell<usize>,
    /// Where the caret would be on lines that are long enough, while it moves up and down.
    column: Cell<Option<f64>>,
    tool: RefCell<WordTool>,
    pens: Cell<ink::Pens>,
    last_ink: RefCell<ink::LastInk>,
    /// How hard the pen that went down last is pressed.
    force: Cell<Option<f64>>,
    drag: RefCell<Drag>,
    /// The last press was one of a finger, which needs larger things to take.
    is_touched: Cell<bool>,
    /// Scrolls while something is dragged out of the visible part.
    scrolling: RefCell<Option<Subscription>>,
    /// Where the pointer is in the control.
    pointer: Cell<Option<Point>>,
    /// The table whose handle is shown, because the pointer is over it.
    hovered: RefCell<Option<tables::Hovered>>,
    /// The mark beside it that adds a row or a column.
    add_mark: RefCell<Option<table_marks::AddMark>>,
    /// The heading whose triangle is shown, because the pointer is over it.
    heading: RefCell<Option<outline::Heading>>,
    /// What the tip at the pointer tells about.
    tip: RefCell<Option<tips::Tip>>,
    /// The picture that is cropped.
    is_cropping: Cell<bool>,
    client: RefCell<Option<Rc<WordTextClient>>>,
    /// Text of an input method that is not finished is in the document.
    is_composing: Cell<bool>,
    /// The key that makes a click follow a link is held.
    follows_links: Cell<bool>,
    /// Another view of the document is the one that the user works in, so this one stays where it
    /// is.
    is_aside: Cell<bool>,
    /// F8: moving the caret selects.
    extends: Cell<bool>,
    is_read_only: Cell<bool>,
    cursor: Cell<Option<StandardCursorType>>,
    marks: RefCell<marks::Known>,
    tool_handlers: Rc<HandlerList<dyn Fn()>>,
    /// The pages or the zoom are others, so rulers and the like have to follow.
    view_handlers: Rc<HandlerList<dyn Fn()>>,
    /// The canvas shows what has changed.
    change_handlers: Rc<HandlerList<dyn Fn(SessionChange)>>,
    menu_handler: RefCell<Option<MenuHandler>>,
    /// Hears of selections that are made with the pointer.
    selecting_handler: RefCell<Option<SelectingHandler>>,
    /// Opens an address of a link.
    link_handler: RefCell<Option<LinkHandler>>,
    /// A double click on an object that has no text.
    open_handler: RefCell<Option<Rc<dyn Fn()>>>,
    /// Shows what can be chosen for a content control.
    control_handler: RefCell<Option<ControlHandler>>,
    /// Opens the dialog or the pane of a command.
    request_handler: RefCell<Option<RequestHandler>>,
    repeated: RefCell<keyboard::Repeated>,
    /// What stays where it is while the pages are laid out for another view or another width.
    anchor: RefCell<Option<view::Anchor>>,
    /// The equation with the caret, and the one it was before an input method began.
    equation: RefCell<Option<equation::EquationEdit>>,
    composed: RefCell<Option<equation::EquationEdit>>,
}

ferro_class!(WordCanvas: Panel);
ferroui_base::ferro_class_info!(WordCanvas {
    new: WordCanvas::new,
    markup: { namespace: "FerroUI.Controls" },
});
ferro_impl_classes!(WordCanvas: StyledElementImpl, InteractiveImpl, PanelImpl, FerroObjectImpl);

#[ferroui_base::ferro_override]
impl ControlImpl for WordCanvas {
    fn on_create_automation_peer(this: &Self) -> Ref<AutomationPeer> {
        crate::automation::canvas_peer(this)
    }
}

impl VisualImpl for WordCanvas {
    fn render(this: &Self, context: &mut DrawingContext) {
        // All of it can be clicked.
        let clear: Rc<dyn IBrush> = overlay::brush(this.ground().unwrap_or(0x00FF_FFFF));
        let bounds = Rect::from_size(this.bounds().size());
        context.draw_rectangle(Some(&clear), None, bounds, 0.0, 0.0, &Default::default());
    }

    fn on_attached_to_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_attached_to_visual_tree(this, e);
        let weak = this.to_ref().downgrade();
        let subscription = this.effective_viewport_changed(move |args| {
            if let Some(this) = weak.upgrade() {
                this.set_viewport(args.effective_viewport());
            }
        });
        *this.viewport_changes.borrow_mut() = Some(subscription);
    }

    fn on_detached_from_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_detached_from_visual_tree(this, e);
        *this.viewport_changes.borrow_mut() = None;
        *this.settling.borrow_mut() = None;
        *this.scrolling.borrow_mut() = None;
    }
}

impl LayoutableImpl for WordCanvas {
    fn measure_override(this: &Self, available: Size) -> Size {
        let seen = this.viewport.get();
        let width = if available.width.is_finite() {
            available.width
        } else {
            seen.width
        };
        let size = this.place_pages(width);
        for view in this.views.borrow().iter() {
            view.measure(Size::INFINITY);
        }
        this.overlay.measure(size);
        this.caret.measure(Size::INFINITY);
        size
    }

    fn arrange_override(this: &Self, final_size: Size) -> Size {
        let scale = this.render_scale();
        let middle = (final_size.width / 2.0 * scale).round() / scale;
        let is_replaced = this.is_replaced.take();
        let is_moved = this.middle.replace(middle) != middle || is_replaced;
        for view in this.views.borrow().iter() {
            if let Some(place) = this.page_rect(view.page()) {
                let size = view.desired_size();
                view.arrange(Rect::new(place.x, place.y, size.width, size.height));
            }
        }
        this.overlay.arrange(Rect::from_size(final_size));
        this.caret.arrange(Rect::from_size(final_size));
        if is_moved {
            this.view_changed();
        }
        final_size
    }
}

impl WordCanvas {
    fn static_constructor() {
        InputElement::focusable_property().override_default_value::<WordCanvas>(true);
        Visual::clip_to_bounds_property().override_default_value::<WordCanvas>(false);
        InputElement::text_input_method_client_requested_event()
            .add_class_handler::<WordCanvas>(|canvas, e| {
                if !canvas.is_read_only() && canvas.session.borrow().is_some() {
                    let client = canvas.client.borrow().clone();
                    e.set_client(client.map(|client| client as Rc<dyn TextInputMethodClient>));
                }
            })
            .detach();
        crate::clipboard::register_drops();
    }

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Panel::construct(),
            overlay: WordOverlay::new(),
            caret: CaretView::new(),
            views: RefCell::default(),
            session: RefCell::default(),
            changes: RefCell::default(),
            viewport_changes: RefCell::default(),
            zoom: Cell::new(1.0),
            sharp: Cell::new(1.0),
            settling: RefCell::default(),
            places: RefCell::default(),
            is_replaced: Cell::default(),
            middle: Cell::new(0.0),
            viewport: Cell::default(),
            focus_page: Cell::new(0),
            column: Cell::new(None),
            tool: RefCell::new(WordTool::Select),
            pens: Cell::default(),
            last_ink: RefCell::default(),
            force: Cell::new(None),
            drag: RefCell::new(Drag::None),
            is_touched: Cell::new(false),
            scrolling: RefCell::default(),
            pointer: Cell::new(None),
            hovered: RefCell::default(),
            add_mark: RefCell::default(),
            heading: RefCell::default(),
            is_cropping: Cell::new(false),
            client: RefCell::default(),
            is_composing: Cell::new(false),
            follows_links: Cell::new(false),
            is_aside: Cell::new(false),
            extends: Cell::new(false),
            is_read_only: Cell::new(false),
            tip: RefCell::new(None),
            cursor: Cell::new(None),
            marks: RefCell::default(),
            tool_handlers: Rc::new(HandlerList::new()),
            view_handlers: Rc::new(HandlerList::new()),
            change_handlers: Rc::new(HandlerList::new()),
            menu_handler: RefCell::default(),
            selecting_handler: RefCell::default(),
            link_handler: RefCell::default(),
            open_handler: RefCell::default(),
            control_handler: RefCell::default(),
            request_handler: RefCell::default(),
            repeated: RefCell::default(),
            anchor: RefCell::default(),
            equation: RefCell::default(),
            composed: RefCell::default(),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.overlay.set_canvas(&this);
        this.children().add(this.overlay.clone());
        this.children().add(this.caret.clone());
        *this.client.borrow_mut() = Some(WordTextClient::new(this.downgrade()));
        ferroui_base::input::DragDrop::set_allow_drop(&this, true);
        this
    }

    pub fn session(&self) -> Option<Rc<WordSession>> {
        self.session.borrow().clone()
    }

    /// Edits the document of a session.
    pub fn set_session(&self, session: Option<&Rc<WordSession>>) {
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
        self.on_changed(SessionChange::ALL);
    }

    fn on_changed(&self, change: SessionChange) {
        let Some(session) = self.session() else {
            self.views.borrow_mut().drain(..).for_each(|view| {
                self.children().remove(view);
            });
            self.caret.hide();
            self.invalidate_measure();
            return;
        };
        if change.reset {
            self.forget_equation();
            self.cancel_drag();
            self.is_composing.set(false);
            self.extends.set(false);
            self.focus_page.set(0);
            self.column.set(None);
        }
        if change.options || change.reset {
            let is_read_only = self.is_read_only();
            session.ask(|editor| editor.read_only = is_read_only);
            self.rearrange();
        }
        if change.document || change.selection {
            self.check_equation(&session);
            self.show_selection(&session);
        }
        if change.selection && self.is_cropping.get() && self.selected_object().is_none() {
            self.is_cropping.set(false);
        }
        if change.document || change.selection {
            // The page of the caret is made first, so that it can be scrolled to.
            let focus = session.read(|editor| editor.selection().focus.clone());
            if let Some(page) = session.page_of(&focus, self.focus_page.get()) {
                self.focus_page.set(page);
            }
        }
        if change.document || change.pages || change.options {
            self.update_pages();
        } else {
            self.update_marks();
        }
        if (change.document || change.options) && self.heading.borrow().is_some() {
            self.update_heading(self.pointer.get());
        }
        self.overlay.invalidate_visual();
        if change.document || change.selection {
            self.update_caret(!self.is_aside.get());
            self.notify_text_client(change);
        } else if change.pages {
            self.update_caret(false);
        }
        if change.document || change.pages || change.selection {
            self.view_changed();
        }
        self.update_cursor();
        for (_, handler) in self.change_handlers.snapshot().iter() {
            handler(change);
        }
        if change.document || change.selection || change.pages {
            crate::automation::refresh(self);
        }
    }

    /// Calls a handler when the canvas shows a change, also of a session that it gets later.
    pub(crate) fn changed(&self, handler: impl Fn(SessionChange) + 'static) -> Subscription {
        let handlers = Rc::clone(&self.change_handlers);
        let token = handlers.add(Rc::new(handler));
        Subscription::new(Disposable::create(move || {
            handlers.remove(token);
        }))
    }

    pub(crate) fn set_is_aside(&self, value: bool) {
        self.is_aside.set(value);
        if value {
            self.cancel_drag();
            self.end_composition();
            self.forget_equation();
            self.extends.set(false);
            self.is_cropping.set(false);
            self.overlay.invalidate_visual();
        }
    }

    fn view_changed(&self) {
        self.overlay.invalidate_visual();
        self.update_caret(false);
        for (_, handler) in self.view_handlers.snapshot().iter() {
            handler();
        }
    }

    /// Calls a handler when the pages are at other places or at another zoom.
    pub fn moved(&self, handler: impl Fn() + 'static) {
        self.view_handlers.add(Rc::new(handler));
    }

    pub(crate) fn read<T>(&self, read: impl FnOnce(&Editor) -> T) -> Option<T> {
        self.session().map(|session| session.read(read))
    }

    pub(crate) fn edit<T>(&self, edit: impl FnOnce(&mut Editor) -> T) -> Option<T> {
        self.session().map(|session| session.edit(edit))
    }

    // ----- Places -----

    fn render_scale(&self) -> f64 {
        TopLevel::get_top_level(Some(self))
            .map_or(1.0, |top| top.render_scaling())
            .max(0.1)
    }

    fn set_viewport(&self, viewport: Rect) {
        let old = self.viewport.replace(viewport);
        if old == viewport {
            return;
        }
        if old.size() != viewport.size() {
            self.rearrange();
        }
        if old.width != viewport.width {
            self.invalidate_measure();
        } else {
            self.show_pages();
        }
        self.view_changed();
    }

    /// The part of the canvas that is seen.
    pub fn viewport(&self) -> Rect {
        self.viewport.get()
    }

    /// Gives each page its place. Returns the size of all of them.
    fn place_pages(&self, width: f64) -> Size {
        let Some(session) = self.session() else {
            return Size::default();
        };
        let mut size = Size::default();
        // Pages that are made while they are shown can be more or others than were expected.
        for _ in 0..3 {
            let (count, pages) = session.layout(|layout, _| {
                let count = layout.page_count();
                (
                    count,
                    (0..count)
                        .map(|page| layout.page_size(page))
                        .collect::<Vec<_>>(),
                )
            });
            size = self.place(&session, &pages, width);
            self.show_pages();
            if session.layout(|layout, _| layout.page_count()) == count {
                break;
            }
        }
        size
    }

    fn put_places(&self, places: Vec<Rect>) {
        if *self.places.borrow() != places {
            *self.places.borrow_mut() = places;
            self.is_replaced.set(true);
        }
    }

    fn place(&self, session: &WordSession, pages: &[(f64, f64)], width: f64) -> Size {
        let (zoom, scale) = (self.zoom.get(), self.render_scale());
        let whole = |value: f64| (value * scale).round() / scale;
        let options = session.view_options();
        let arrangement = options.layout.arrangement;
        if arrangement.is_seamless() {
            let widest = pages.iter().map(|page| page.0 * zoom).fold(0.0, f64::max);
            let left = whole(-width.max(widest) / 2.0);
            let mut top = 0.0;
            let places = pages.iter().map(|(wide, tall)| {
                let place = Rect::new(left, whole(top), wide * zoom, tall * zoom);
                top += tall * zoom;
                place
            });
            self.put_places(places.collect());
            return Size::new((widest - 0.01).ceil(), top.ceil());
        }
        let most = match options.flow {
            _ if !arrangement.has_edges() => self.reading_columns(session),
            PageFlow::Column => 1,
            PageFlow::Side(count) => usize::from(count.max(1)),
            PageFlow::Rows => usize::MAX,
        };
        let (edge, gap) = if arrangement.has_edges() {
            (MARGIN, GAP)
        } else {
            (0.0, 0.0)
        };
        let room = (width - 2.0 * edge).max(0.0);
        let mut places = Vec::with_capacity(pages.len());
        let (mut top, mut widest, mut next) = (edge, 0.0_f64, 0);
        while next < pages.len() {
            let (mut across, mut high, mut count) = (0.0, 0.0_f64, 0);
            while count < most && next + count < pages.len() {
                let (wide, tall) = pages[next + count];
                let end = across + wide * zoom + if count > 0 { gap } else { 0.0 };
                if count > 0 && most == usize::MAX && end > room {
                    break;
                }
                (across, high, count) = (end, high.max(tall * zoom), count + 1);
            }
            let mut left = -across / 2.0;
            for (wide, tall) in &pages[next..next + count] {
                places.push(Rect::new(whole(left), whole(top), wide * zoom, tall * zoom));
                left += wide * zoom + gap;
            }
            widest = widest.max(across);
            top += high + gap;
            next += count;
        }
        self.put_places(places);
        Size::new(
            (widest + 2.0 * edge - 0.01).ceil(),
            (top - gap + edge - 0.01).ceil(),
        )
    }

    /// The pages that are in a part of the canvas.
    fn pages_in(&self, top: f64, bottom: f64) -> Range<usize> {
        let places = self.places.borrow();
        let first = places.partition_point(|place| place.bottom() < top);
        let last = places.partition_point(|place| place.y <= bottom);
        first.min(last)..last
    }

    /// Gives the pages that are seen a control, and those a little before and behind them.
    fn show_pages(&self) {
        let Some(session) = self.session() else {
            return;
        };
        let seen = self.viewport.get();
        let height = if seen.height > 0.0 {
            seen.height
        } else {
            1000.0
        };
        let near = (height / 2.0).min(600.0);
        let wanted = self.pages_in(seen.y - near, seen.y + height + near);
        let end = wanted.end;
        session.layout(|layout, _| {
            for page in wanted.clone() {
                if !layout.ensure_page_within(page, PATIENCE) {
                    break;
                }
            }
        });
        let options = self.paint_options(&session);
        let has_edges = self.arrangement().has_edges();
        let mut views = self.views.borrow_mut();
        let mut free: Vec<Ref<PageView>> = Vec::new();
        views.retain(|view| {
            let is_kept = wanted.contains(&view.page());
            if !is_kept {
                free.push(view.clone());
            }
            is_kept
        });
        for page in wanted {
            let known = views.iter().find(|view| view.page() == page).cloned();
            let view = known.unwrap_or_else(|| {
                let view = free.pop().unwrap_or_else(|| {
                    let view = PageView::new();
                    // Below the overlay and the caret.
                    self.children().insert(0, view.clone());
                    view
                });
                views.push(view.clone());
                view
            });
            view.set_scale(self.zoom.get());
            view.show(&session, page, options, has_edges);
        }
        for view in free {
            self.children().remove(view);
        }
        drop(views);
        debug_assert!(end <= self.places.borrow().len());
        self.update_marks();
        self.invalidate_arrange();
    }

    fn paint_options(&self, session: &WordSession) -> PaintOptions {
        let view = session.view_options();
        PaintOptions {
            scale: self.sharp.get() * self.render_scale(),
            marks: view.shows_marks,
            gridlines: view.shows_gridlines,
            form_shading: session.read(|editor| {
                !editor
                    .document()
                    .settings
                    .flag(crate::commands::NO_FORM_SHADING)
            }),
            pale: Some(if self.is_in_edge() {
                Pale::Body
            } else {
                Pale::HeadersAndFooters
            }),
            background: true,
            ..PaintOptions::default()
        }
    }

    /// Whether the caret is in a header or a footer, or in a text box there.
    pub(crate) fn is_in_edge(&self) -> bool {
        self.edge_story().is_some()
    }

    /// Shows the pages as they are now.
    fn update_pages(&self) {
        let Some(session) = self.session() else {
            return;
        };
        // Only other sizes or another count of pages need places anew.
        let is_same = session.layout(|layout, _| {
            let places = self.places.borrow();
            let zoom = self.zoom.get();
            layout.page_count() == places.len()
                && places.iter().enumerate().all(|(page, place)| {
                    let size = layout.page_size(page);
                    (size.0 * zoom, size.1 * zoom) == (place.width, place.height)
                })
        });
        if is_same {
            self.show_pages();
        }
        if !is_same || self.places.borrow().is_empty() {
            self.invalidate_measure();
        }
    }

    // ----- Zoom -----

    pub fn zoom(&self) -> f64 {
        self.zoom.get()
    }

    /// Shows the pages larger or smaller. While the zoom changes quickly, they stay as they were
    /// recorded and the compositor makes them larger.
    pub(crate) fn set_zoom(&self, zoom: f64, is_gesture: bool) {
        if self.zoom.replace(zoom) == zoom {
            return;
        }
        if is_gesture {
            let weak = self.to_ref().downgrade();
            let settle = move || {
                if let Some(this) = weak.upgrade() {
                    this.sharpen();
                }
            };
            *self.settling.borrow_mut() = Some(DispatcherTimer::run_once(
                settle,
                SETTLE,
                DispatcherPriority::BACKGROUND,
            ));
        } else {
            self.sharp.set(zoom);
        }
        for view in self.views.borrow().iter() {
            view.set_scale(zoom);
        }
        self.rearrange();
        self.invalidate_measure();
        self.view_changed();
    }

    fn sharpen(&self) {
        *self.settling.borrow_mut() = None;
        if self.sharp.replace(self.zoom.get()) != self.zoom.get() {
            self.show_pages();
        }
    }

    // ----- Coordinates -----

    /// The place of a page in the control.
    pub fn page_rect(&self, page: usize) -> Option<Rect> {
        let place = *self.places.borrow().get(page)?;
        Some(Rect::new(
            place.x + self.middle.get(),
            place.y,
            place.width,
            place.height,
        ))
    }

    /// From a page to the control.
    pub fn to_canvas(&self, page: usize, point: Point) -> Point {
        let place = self.page_rect(page).unwrap_or_default();
        let zoom = self.zoom.get();
        Point::new(place.x + point.x * zoom, place.y + point.y * zoom)
    }

    pub fn to_canvas_rect(&self, page: usize, rect: Rect) -> Rect {
        let corner = self.to_canvas(page, rect.position());
        let zoom = self.zoom.get();
        Rect::new(corner.x, corner.y, rect.width * zoom, rect.height * zoom)
    }

    /// From the control to the coordinates of a page.
    pub fn to_page(&self, page: usize, point: Point) -> Point {
        let place = self.page_rect(page).unwrap_or_default();
        let zoom = self.zoom.get();
        Point::new((point.x - place.x) / zoom, (point.y - place.y) / zoom)
    }

    /// The page nearest to a point.
    pub fn page_at(&self, point: Point) -> Option<usize> {
        let places = self.places.borrow();
        // Of pages side by side only the row at the height of the point counts.
        let gap = if self.arrangement().has_edges() {
            GAP
        } else {
            0.0
        };
        let first = places.partition_point(|place| place.bottom() + gap / 2.0 < point.y);
        let first = first.min(places.len().checked_sub(1)?);
        let x = point.x - self.middle.get();
        let top = places[first].y;
        let row = places[first..].iter().take_while(|place| place.y == top);
        let away = |place: &Rect| (place.x - x).max(x - place.right()).max(0.0);
        let nearest = row
            .enumerate()
            .min_by(|one, two| away(one.1).total_cmp(&away(two.1)));
        nearest.map(|(index, _)| first + index)
    }

    /// The pages that have a control.
    pub(crate) fn shown_pages(&self) -> Vec<usize> {
        let mut pages: Vec<usize> = self.views.borrow().iter().map(|view| view.page()).collect();
        pages.sort_unstable();
        pages
    }

    /// The controls of the pages, for tests and measurements.
    pub fn page_views(&self) -> Vec<Ref<PageView>> {
        self.views.borrow().clone()
    }

    /// The page with the caret.
    pub fn focus_page(&self) -> usize {
        self.focus_page.get()
    }

    /// The page with the caret where it is seen, or else the one in the middle of the visible part.
    pub fn current_page(&self) -> usize {
        let seen = self.viewport.get();
        let page = self.focus_page.get();
        let is_seen = |place: Rect| place.y < seen.bottom() && place.bottom() > seen.y;
        if self.page_rect(page).is_some_and(is_seen) {
            return page;
        }
        self.page_at(Point::new(self.middle.get(), seen.y + seen.height / 2.0))
            .unwrap_or(0)
    }

    /// Scrolls to a page.
    pub fn show_page(&self, page: usize) {
        let Some(session) = self.session() else {
            return;
        };
        session.layout(|layout, _| layout.ensure_page(page));
        self.update_pages();
        self.update_layout();
        if let Some(place) = self.page_rect(page) {
            let seen = self.viewport.get();
            self.bring_into_view_rect(Rect::new(
                place.x,
                if self.arrangement().has_edges() {
                    place.y - GAP
                } else {
                    place.y
                },
                place.width.min(seen.width.max(1.0)),
                seen.height.max(1.0),
            ));
        }
    }

    /// Scrolls to a page and puts the caret at its start.
    pub fn go_to_page(&self, page: usize) {
        self.show_page(page);
        let Some(session) = self.session() else {
            return;
        };
        let start = session.layout(|layout, _| {
            let margins = layout.page_margins(page)?;
            Some((margins.x + 1.0, margins.y + 1.0))
        });
        let hit = start
            .and_then(|point| session.locate(|_, locator| locator.hit(page, point, Reach::Body)));
        if let Some(hit) = hit {
            self.edit(|editor| editor.set_caret(hit.position));
        }
    }

    /// Scrolls so that a part of the text is seen.
    pub fn show_range(&self, range: &TextRange) {
        let Some(session) = self.session() else {
            return;
        };
        let Some(page) = session.page_of(&range.start, self.focus_page.get()) else {
            return;
        };
        self.update_pages();
        self.update_layout();
        let caret = session.locate(|_, locator| locator.caret(&range.start, false, page));
        if let Some(caret) = caret {
            let area = self.to_canvas_rect(caret.page, caret.place.bounds());
            // With some of what is around it.
            self.bring_into_view_rect(area.inflate(self.viewport.get().height / 6.0));
        }
    }

    // ----- Options -----

    /// Whether the document is only shown.
    pub fn is_read_only(&self) -> bool {
        self.is_read_only.get() || self.view() == WordView::Read
    }

    pub fn set_is_read_only(&self, value: bool) {
        self.is_read_only.set(value);
        let value = self.is_read_only();
        self.edit(|editor| editor.read_only = value);
        self.overlay.invalidate_visual();
        self.update_caret(false);
    }

    pub(crate) fn set_selecting_handler(&self, handler: Option<SelectingHandler>) {
        *self.selecting_handler.borrow_mut() = handler;
    }

    fn tell_selecting(&self, change: Selecting) {
        let handler = self.selecting_handler.borrow().clone();
        if let Some(handler) = handler {
            handler(change);
        }
    }

    pub(crate) fn set_menu_handler(&self, handler: Option<MenuHandler>) {
        *self.menu_handler.borrow_mut() = handler;
    }

    /// Opens the links to other documents and addresses.
    pub fn set_link_handler(&self, handler: Option<LinkHandler>) {
        *self.link_handler.borrow_mut() = handler;
    }

    /// Is called for a double click on an object that has no text.
    pub fn set_open_handler(&self, handler: Option<Rc<dyn Fn()>>) {
        *self.open_handler.borrow_mut() = handler;
    }

    fn set_cursor_type(&self, cursor: StandardCursorType) {
        if self.cursor.replace(Some(cursor)) != Some(cursor) {
            self.set_cursor(Some(Cursor::new(cursor)));
        }
    }

    /// The header or the footer with the caret: also when the caret is in a text box of it.
    pub(crate) fn edge_story(&self) -> Option<ferroui_word_model::StoryId> {
        self.read(|editor| {
            let document = editor.document();
            let mut id = editor.selection().focus.story;
            for _ in 0..8 {
                match document.story(id)?.kind {
                    StoryKind::Header | StoryKind::Footer => return Some(id),
                    StoryKind::TextBox => id = document.drawing_of(id)?.story,
                    _ => return None,
                }
            }
            None
        })
        .flatten()
    }
}
