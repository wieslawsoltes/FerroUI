//! The cells of a worksheet, with everything a pointer and a keyboard do to them.
//!
//! The cells are visuals of the compositor that [`SheetScene`] keeps: scrolling moves tiles that
//! were recorded before, and an edit records the tiles with changed cells. Above them are the
//! handles of drawings and the box that a cell is typed in.

mod assist;
mod auditing;
mod charts;
mod clipboard;
mod controls;
mod diagrams;
mod drawings;
mod editing;
mod keyboard;
mod overlay;
mod placing;
mod pointer;
mod selection;
mod shape_text;
mod shape_view;
mod slicers;
mod split;
mod surface;
#[cfg(test)]
mod tests;
mod typing;

pub(crate) use assist::{popup_with, presenter};
pub(crate) use drawings::DrawingFrame;
pub(crate) use editing::make_plain;
pub use editing::{CellEditMode, GridAnswer, GridQuestion};
pub(crate) use keyboard::{platform_keys, rows_of};
pub use overlay::GridOverlay;
pub(crate) use placing::NewDrawing;
pub(crate) use shape_text::ShapeCaret;
pub use shape_view::ShapeTextView;
pub use surface::SheetSurface;
#[cfg(test)]
pub(crate) use typing::text_of;

use crate::session::{SessionChange, SpreadsheetSession};
use crate::util::brush;
use editing::Editing;
use ferroui_base::input::gesture_recognizers::{GestureRecognizer, PinchGestureRecognizer, ScrollGestureRecognizer};
use ferroui_base::input::{Cursor, InputElement, StandardCursorType};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::{DrawingContext, IBrush};
use ferroui_base::reactive::Subscription;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::utilities::HandlerList;
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_properties, instantiate, FerroObjectImpl, FerroObjectImplExt, FerroProperty,
    FerroPropertyChangedEventArgs, Point, Rect, Ref, Size, StyledElementImpl, StyledProperty, Vector, Visual, VisualImpl,
    VisualImplExt, VisualTreeAttachmentEventArgs,
};
use ferroui_controls::automation::peers::AutomationPeer;
use ferroui_controls::primitives::{RangeBase, ScrollBar, ScrollEventType};
use ferroui_controls::{Border, ControlImpl, Panel, PanelImpl, RichEditBox, TopLevel};
use ferroui_controls_office::PartsAutomationPeer;
use ferroui_openxml_charts::Part;
use ferroui_openxml_diagram::Diagram;
use ferroui_spreadsheet_core::address::{CellRef, RangeRef};
use ferroui_spreadsheet_core::drawing::DrawingContent;
use ferroui_spreadsheet_core::{SheetId, SheetKind, Workbook};
use ferroui_spreadsheet_rendering::{
    Band, Cache, Colors, DrawingLayer, Hit, Overlay, SceneView, SheetLayout, SheetScene, Track, ViewLayout,
};
use pointer::Drag;
use rustc_hash::FxHashMap;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// Decides whether a double click begins to edit a cell: what it gets does so.
#[cfg(feature = "macros")]
type EditGate = Rc<dyn Fn(CellRef, Box<dyn FnOnce()>)>;

/// The smallest and the largest zoom in percent, which are those of Excel.
pub const MIN_ZOOM: u32 = 10;
pub const MAX_ZOOM: u32 = 400;
/// What one notch of the wheel with Control held adds to the zoom, in percent.
const WHEEL_ZOOM_STEP: f64 = 10.0;
/// How far one notch of the wheel scrolls: three rows.
const WHEEL_STEP: f64 = 60.0;

/// Which part of a worksheet is shown. It stays with its cell when sizes change.
#[derive(Clone, Copy, Debug, Default)]
struct Corner {
    /// In device pixels.
    scroll: (i64, i64),
    /// The cell at the corner, and how much of it is beyond the edge.
    cell: (u32, u32),
    part: (f64, f64),
}

impl Corner {
    fn at(cell: CellRef) -> Self {
        Self { cell: (cell.column, cell.row), ..Self::default() }
    }

    fn cell_ref(&self) -> CellRef {
        CellRef::new(self.cell.1, self.cell.0)
    }

    /// Where the corner is scrolled to, with sizes that can have changed.
    fn found_in(&self, sheet: &SheetLayout) -> Self {
        let along = |track: &Track, index: u32, part: f64| {
            // The first page is seen with its margin.
            if index == 0 && part == 0.0 {
                0
            } else {
                track.start(index) + (f64::from(track.size(index)) * part).round() as i64
            }
        };
        let scroll = (along(&sheet.columns, self.cell.0, self.part.0), along(&sheet.rows, self.cell.1, self.part.1));
        Self { scroll, ..*self }
    }
}

/// What the grid shows of a worksheet.
#[derive(Clone, Copy, Debug, Default)]
struct Place {
    /// The part that scrolls: of a split window that behind and below the lines.
    main: Corner,
    /// The part of a split window in front of the line between columns, and above that between rows.
    first: Corner,
    /// Whether the part that is scrolled and clicked in is in front of, and above, these lines.
    in_first: (bool, bool),
}

impl Place {
    /// Where a part of the window is scrolled to.
    fn scroll_of(&self, part: (bool, bool)) -> (i64, i64) {
        let corner = |is_first: bool| if is_first { &self.first } else { &self.main };
        (corner(part.0).scroll.0, corner(part.1).scroll.1)
    }

    fn scroll(&self) -> (i64, i64) {
        self.scroll_of(self.in_first)
    }
}

/// A kind of thing that is asked for with the right button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridMenu {
    Cells,
    Rows,
    Columns,
    /// Pictures, shapes and charts that are selected.
    Drawings,
}

/// What the grid leaves to the control around it.
#[derive(Clone, Debug, PartialEq)]
pub enum GridRequest {
    /// The context menu at a point of the grid.
    Menu(GridMenu, Point),
    /// The button of a filter: the cell of its column, and the button in the grid.
    Filter(CellRef, Rect),
    /// The button of a field on the chart of a pivot table, and where it is in the grid.
    ChartField(u32, Rect),
    /// The button that shows or hides what is inside of an item of a pivot table.
    Expand(CellRef),
    /// A double click on a value of a pivot table.
    PivotDetails(CellRef),
    /// A double click on a drawing whose text is not edited with it.
    OpenDrawing(u32),
    /// Items of a slicer were chosen, by their places: the name of its filter, and the items that
    /// stay. Without one everything does.
    Slice(Arc<str>, Vec<usize>),
    /// A click on a button with the macro of this name.
    RunMacro(Arc<str>, u32),
    /// A link to a place outside of the workbook.
    OpenAddress(String),
    /// The text that tells how to insert a function.
    InsertFunction,
    /// The button beside a cell that looks like a mistake.
    Problem(ferroui_spreadsheet_core::problems::Problem),
    /// A click into the room for the headers of a page in Page Layout, or for its footers.
    Headers { is_footer: bool },
}

/// The cells of the worksheet that a session shows.
#[repr(C)]
pub struct SpreadsheetGrid {
    base: Panel,
    surface: Ref<SheetSurface>,
    overlay: Ref<GridOverlay>,
    /// What has the focus while a shape is typed into.
    shape_view: Ref<ShapeTextView>,
    shape_caret: RefCell<Option<ShapeCaret>>,
    cell_box: Ref<RichEditBox>,
    /// The room around the text in the box, with the color of the cell.
    cell_back: Ref<Border>,
    /// The formula bar, which shows and changes the same text.
    bar: RefCell<Option<Ref<RichEditBox>>>,
    bar_changes: RefCell<Vec<Subscription>>,
    session: RefCell<Option<Rc<SpreadsheetSession>>>,
    changes: RefCell<Option<Subscription>>,
    scaling: RefCell<Option<Subscription>>,
    scene: RefCell<Option<SheetScene>>,
    colors: Cell<Colors>,
    places: RefCell<FxHashMap<SheetId, Place>>,
    bars: RefCell<[Option<Ref<ScrollBar>>; 2]>,
    bar_events: RefCell<Vec<Subscription>>,
    is_fetching: Cell<bool>,
    drag: RefCell<Drag>,
    hovered_slicer: Cell<Option<u32>>,
    /// The item of a slicer that a click with Shift begins at.
    last_sliced: Cell<Option<(u32, usize)>>,
    /// The same for an item of a list box.
    last_listed: Cell<Option<(u32, u32)>>,
    /// How many times form controls were pressed.
    control_presses: Cell<u32>,
    /// The timer that scrolls while something is dragged beyond the edge, and where the pointer is.
    auto_scroll: RefCell<Option<Subscription>>,
    pointer: Cell<Option<Point>>,
    cursor: Cell<Option<StandardCursorType>>,
    /// The cell where the other end of the last selected range is.
    anchor: Cell<Option<CellRef>>,
    /// Where Tab started, for the column that Enter goes back to.
    tab_start: Cell<Option<u32>>,
    /// Shift+F8 and F8: a click or an arrow adds a range, or changes the last one.
    extends: Cell<Extends>,
    /// Whether the End key was pressed, and the next arrow goes to the edge.
    is_end_mode: Cell<bool>,
    selected_drawings: RefCell<Vec<u32>>,
    /// The cells that were selected when the drawings were. Going to others leaves the drawings.
    cells_behind: RefCell<Vec<RangeRef>>,
    /// The selected part of the selected chart.
    chart_part: Cell<Option<Part>>,
    /// The diagram that was read last, and what it was read from.
    known_diagram: RefCell<Option<(DrawingContent, Rc<Diagram>)>>,
    /// The selected node of the selected SmartArt graphic.
    diagram_node: RefCell<Option<ferroui_openxml::SmallStr>>,
    /// The arrows between formulas and the cells that they read.
    traces: RefCell<Vec<ferroui_spreadsheet_core::edit::Trace>>,
    /// The cells with circles around their invalid values.
    circles: RefCell<Vec<(SheetId, CellRef)>>,
    /// Who is asked before a double click begins to edit a cell.
    #[cfg(feature = "macros")]
    edit_gate: RefCell<Option<EditGate>>,
    editing: RefCell<Option<Editing>>,
    is_writing: Cell<bool>,
    assist: RefCell<assist::Assist>,
    is_read_only: Cell<bool>,
    /// Whether an entry that the column has already is completed.
    completes_entries: Cell<bool>,
    /// How many formulas needed their own result when the user was told about it.
    known_cycles: Cell<usize>,
    /// The last press was of a finger: the keyboard on the screen stays closed.
    is_touched: Cell<bool>,
    marches: RefCell<Option<Subscription>>,
    march: Cell<u32>,
    pinch: Cell<f64>,
    pinch_start: Cell<f64>,
    /// What was filled last: the worksheet, what it was filled from, and all of it.
    last_fill: Cell<Option<(SheetId, RangeRef, RangeRef)>>,
    /// Whether a press on the cells begins a rectangle that selects drawings.
    picks_drawings: Cell<bool>,
    writes_pivot_queries: Cell<bool>,
    /// What the next press of the pointer begins to draw.
    new_drawing: RefCell<Option<NewDrawing>>,
    /// The number of the last copy of cells, which is on the clipboard too.
    copied_number: Cell<u64>,
    /// Whether the last paste was a usual one.
    last_paste: Cell<bool>,
    #[allow(clippy::type_complexity)]
    requests: Rc<HandlerList<dyn Fn(&GridRequest)>>,
    #[allow(clippy::type_complexity)]
    questions: RefCell<Option<Rc<dyn Fn(GridQuestion)>>>,
    /// The state of the grid is another one: the mode, the selected drawings or the zoom.
    state_handlers: Rc<HandlerList<dyn Fn()>>,
    /// What the last update of the scene recorded, for the tests.
    work: Cell<ferroui_spreadsheet_rendering::Work>,
}

/// What an arrow or a click does to the selection without Shift and Control.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Extends {
    /// Selects something else.
    #[default]
    No,
    /// Moves the end of the last range.
    Last,
    /// Adds another range.
    Another,
}

ferro_class!(SpreadsheetGrid: Panel);
ferroui_base::ferro_class_info!(SpreadsheetGrid {
    new: SpreadsheetGrid::new,
    markup: { namespace: "FerroUI.Controls" },
});
ferro_impl_classes!(SpreadsheetGrid: StyledElementImpl, InteractiveImpl, PanelImpl);

#[ferroui_base::ferro_override]
impl ControlImpl for SpreadsheetGrid {
    fn on_create_automation_peer(this: &Self) -> Ref<AutomationPeer> {
        crate::automation::grid_peer(this)
    }
}

ferro_properties! {
    impl SpreadsheetGrid {
        /// What is behind the headings of rows and columns.
        pub fn heading_background_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
            FerroProperty::register::<SpreadsheetGrid, _>("HeadingBackground", None)
        }

        /// The letters and numbers of the headings.
        pub fn heading_foreground_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
            FerroProperty::register::<SpreadsheetGrid, _>("HeadingForeground", None)
        }

        /// The lines between the headings.
        pub fn heading_border_brush_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
            FerroProperty::register::<SpreadsheetGrid, _>("HeadingBorderBrush", None)
        }

        /// The frame of the selection.
        pub fn accent_brush_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
            FerroProperty::register::<SpreadsheetGrid, _>("AccentBrush", None)
        }
    }
}

impl FerroObjectImpl for SpreadsheetGrid {
    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);
        let property = change.property();
        let of_colors = [
            Self::heading_background_property().as_property(),
            Self::heading_foreground_property().as_property(),
            Self::heading_border_brush_property().as_property(),
            Self::accent_brush_property().as_property(),
            Panel::background_property().as_property(),
        ];
        if of_colors.contains(&property) {
            this.update_colors();
        }
    }
}

impl VisualImpl for SpreadsheetGrid {
    fn render(this: &Self, context: &mut DrawingContext) {
        // All of it can be clicked.
        let bounds = Rect::from_size(this.bounds().size());
        context.draw_rectangle(Some(&brush(0x00FF_FFFF)), None, bounds, 0.0, 0.0, &Default::default());
    }

    fn on_attached_to_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_attached_to_visual_tree(this, e);
        let weak = this.to_ref().downgrade();
        *this.scaling.borrow_mut() = TopLevel::get_top_level(Some(this)).map(|top_level| {
            top_level.scaling_changed(move || {
                if let Some(this) = weak.upgrade() {
                    this.refresh();
                }
            })
        });
        this.invalidate_arrange();
    }

    fn on_detached_from_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_detached_from_visual_tree(this, e);
        *this.scaling.borrow_mut() = None;
        *this.marches.borrow_mut() = None;
        *this.auto_scroll.borrow_mut() = None;
        this.close_assist();
        this.surface.host(None);
        drop(this.scene.take());
    }
}

impl LayoutableImpl for SpreadsheetGrid {
    fn measure_override(this: &Self, available: Size) -> Size {
        this.surface.measure(available);
        this.overlay.measure(available);
        this.shape_view.measure(available);
        this.measure_cell_box();
        let usual = |length: f64, usual: f64| if length.is_finite() { length } else { usual };
        Size::new(usual(available.width, 600.0), usual(available.height, 400.0))
    }

    fn arrange_override(this: &Self, final_size: Size) -> Size {
        this.surface.arrange(Rect::from_size(final_size));
        this.overlay.arrange(Rect::from_size(final_size));
        this.shape_view.arrange(Rect::from_size(final_size));
        let size = this.scene.borrow().as_ref().map(|scene| scene.settings().size);
        if size != Some(final_size) {
            this.refresh_sized(final_size);
        }
        this.arrange_cell_box(final_size);
        final_size
    }
}

impl SpreadsheetGrid {
    fn static_constructor() {
        InputElement::focusable_property().override_default_value::<SpreadsheetGrid>(true);
        Visual::clip_to_bounds_property().override_default_value::<SpreadsheetGrid>(true);
        pointer::register();
        keyboard::register();
        editing::register();
    }

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Panel::construct(),
            surface: SheetSurface::new(),
            overlay: GridOverlay::new(),
            shape_view: ShapeTextView::new(),
            shape_caret: RefCell::default(),
            cell_box: RichEditBox::new(),
            cell_back: Border::new(),
            bar: RefCell::default(),
            bar_changes: RefCell::default(),
            session: RefCell::default(),
            changes: RefCell::default(),
            scaling: RefCell::default(),
            scene: RefCell::default(),
            colors: Cell::new(Colors::default()),
            places: RefCell::default(),
            bars: RefCell::default(),
            bar_events: RefCell::default(),
            is_fetching: Cell::new(false),
            drag: RefCell::new(Drag::None),
            hovered_slicer: Cell::default(),
            last_sliced: Cell::default(),
            last_listed: Cell::default(),
            control_presses: Cell::default(),
            auto_scroll: RefCell::default(),
            pointer: Cell::new(None),
            cursor: Cell::new(None),
            anchor: Cell::new(None),
            tab_start: Cell::new(None),
            extends: Cell::default(),
            is_end_mode: Cell::new(false),
            selected_drawings: RefCell::default(),
            cells_behind: RefCell::default(),
            chart_part: Cell::default(),
            known_diagram: RefCell::default(),
            diagram_node: RefCell::default(),
            traces: RefCell::default(),
            circles: RefCell::default(),
            #[cfg(feature = "macros")]
            edit_gate: RefCell::default(),
            editing: RefCell::default(),
            is_writing: Cell::new(false),
            assist: RefCell::default(),
            is_read_only: Cell::new(false),
            completes_entries: Cell::new(true),
            known_cycles: Cell::new(0),
            is_touched: Cell::new(false),
            marches: RefCell::default(),
            march: Cell::new(0),
            pinch: Cell::new(1.0),
            pinch_start: Cell::new(100.0),
            last_fill: Cell::new(None),
            picks_drawings: Cell::new(false),
            writes_pivot_queries: Cell::new(true),
            new_drawing: RefCell::default(),
            copied_number: Cell::new(0),
            last_paste: Cell::new(false),
            requests: Rc::new(HandlerList::new()),
            questions: RefCell::default(),
            state_handlers: Rc::new(HandlerList::new()),
            work: Cell::default(),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.overlay.set_grid(&this);
        this.shape_view.set_grid(&this);
        this.set_up_cell_box();
        let children = this.children();
        children.add(this.surface.clone());
        children.add(this.overlay.clone());
        children.add(this.shape_view.clone());
        children.add(this.cell_back.clone());
        children.add(this.cell_box.clone());
        let scroll = ScrollGestureRecognizer::new();
        scroll.set_can_horizontally_scroll(true);
        scroll.set_can_vertically_scroll(true);
        scroll.set_is_scroll_inertia_enabled(true);
        this.gesture_recognizers().add(scroll.upcast::<GestureRecognizer>());
        this.gesture_recognizers().add(PinchGestureRecognizer::new().upcast::<GestureRecognizer>());
        ferroui_base::input::DragDrop::set_allow_drop(&this, true);
        this
    }

    pub fn session(&self) -> Option<Rc<SpreadsheetSession>> {
        self.session.borrow().clone()
    }

    /// Shows the workbook of a session, or nothing.
    pub fn set_session(&self, session: Option<&Rc<SpreadsheetSession>>) {
        self.cancel_edit();
        *self.changes.borrow_mut() = None;
        *self.session.borrow_mut() = session.cloned();
        self.places.borrow_mut().clear();
        self.surface.host(None);
        drop(self.scene.take());
        if let Some(session) = session {
            let weak = self.to_ref().downgrade();
            *self.changes.borrow_mut() = Some(session.changed(move |change| {
                if let Some(this) = weak.upgrade() {
                    this.on_changed(change);
                }
            }));
        }
        self.on_changed(SessionChange { workbook: true, view: true, sheet: true, options: true, reset: true });
    }

    fn on_changed(&self, change: SessionChange) {
        if change.reset {
            self.cancel_edit();
            self.places.borrow_mut().clear();
            self.traces.borrow_mut().clear();
            if let (Some(scene), Some(session)) = (self.scene.borrow_mut().as_mut(), self.session()) {
                scene.set_drawings(drawing_layer(&session));
            }
        }
        if change.reset {
            self.circles.take();
        }
        if change.reset || change.sheet {
            self.cancel_drag();
            self.anchor.set(None);
            self.tab_start.set(None);
            self.end_shape_text();
            *self.selected_drawings.borrow_mut() = self.sheet_chart().into_iter().collect();
            self.chart_part.set(None);
            self.diagram_node.take();
            self.extends.set(Extends::No);
        }
        if change.options {
            self.update_marches();
        }
        if change.workbook {
            self.forget_lost_drawings();
            self.update_traces();
            self.update_circles();
        } else if change.view && !change.sheet && !self.selected_drawings.borrow().is_empty() {
            let is_elsewhere = self.session().is_some_and(|session| session.selection() != *self.cells_behind.borrow());
            if is_elsewhere {
                self.select_drawings(&[]);
            }
        }
        self.refresh();
        self.keep_shape_caret();
        if change.view || change.sheet || change.workbook {
            self.place_cell_box();
            self.show_cell_in_bar();
        }
        if change.view && !change.workbook && self.edit_mode().is_none() {
            self.close_assist();
            self.show_prompt();
        }
    }

    /// The box above the active cell that the keys and the input method type into.
    pub fn cell_box(&self) -> &Ref<RichEditBox> {
        &self.cell_box
    }

    /// What has the focus while a shape is typed into.
    pub fn shape_view(&self) -> &Ref<ShapeTextView> {
        &self.shape_view
    }

    pub fn overlay(&self) -> &Ref<GridOverlay> {
        &self.overlay
    }

    /// Whether cells can be looked at and copied from, but not changed.
    pub fn is_read_only(&self) -> bool {
        self.is_read_only.get()
    }

    pub fn set_is_read_only(&self, value: bool) {
        if self.is_read_only.replace(value) != value {
            self.cancel_edit();
            self.end_shape_text();
            self.cell_box.set_is_read_only(value);
            self.refresh();
        }
    }

    /// Calls a handler for what the grid leaves to the control around it.
    pub fn requested(&self, handler: impl Fn(&GridRequest) + 'static) -> Subscription {
        crate::util::subscribe(&self.requests, Rc::new(handler))
    }

    /// Sets who is asked before a double click begins to edit a cell, and then goes on with it.
    #[cfg(feature = "macros")]
    pub(crate) fn set_edit_gate(&self, gate: impl Fn(CellRef, Box<dyn FnOnce()>) + 'static) {
        *self.edit_gate.borrow_mut() = Some(Rc::new(gate));
    }

    fn request(&self, request: &GridRequest) {
        for (_, handler) in self.requests.snapshot().iter() {
            handler(request);
        }
    }

    /// Calls a handler when the mode of editing or the selected drawings are others.
    pub fn state_changed(&self, handler: impl Fn() + 'static) -> Subscription {
        crate::util::subscribe(&self.state_handlers, Rc::new(handler))
    }

    fn raise_state(&self) {
        for (_, handler) in self.state_handlers.snapshot().iter() {
            handler();
        }
    }

    // The scene

    fn density(&self) -> f64 {
        TopLevel::get_top_level(Some(self)).map_or(1.0, |top_level| top_level.render_scaling()).max(0.1)
    }

    /// Whether the sheet is a chart sheet, which has no cells.
    pub fn shows_chart_sheet(&self) -> bool {
        self.read(|_, sheet| sheet.kind != SheetKind::Worksheet) == Some(true)
    }

    /// The chart of a chart sheet, which is always selected.
    pub(super) fn sheet_chart(&self) -> Option<u32> {
        let chart = self.read(|_, sheet| {
            let chart = sheet.drawings.first().filter(|_| sheet.kind != SheetKind::Worksheet);
            chart.map(|drawing| drawing.id)
        });
        chart.flatten()
    }

    fn zoom(&self) -> f64 {
        // A chart that is as large as the window has the zoom that comes out of it.
        if self.read(|_, sheet| sheet.kind != SheetKind::Worksheet && sheet.view.fits_window) == Some(true) {
            if let Some(layout) = self.sheet_layout() {
                return layout.scale.zoom;
            }
        }
        self.session().and_then(|session| session.read_sheet(|_, sheet| f64::from(sheet.view.zoom) / 100.0)).unwrap_or(1.0)
    }

    /// How much larger than at 100 % the cells are: in Page Layout they are as they are printed.
    fn cells_zoom(&self) -> f64 {
        self.sheet_layout().map_or_else(|| self.zoom(), |layout| layout.scale.zoom)
    }

    fn cache(&self, session: &SpreadsheetSession) -> Rc<Cache> {
        Rc::new(crate::pictures::cache(session.text_context(), self.colors.get()))
    }

    fn ensure_scene(&self, session: &SpreadsheetSession) -> bool {
        if self.scene.borrow().is_some() {
            return true;
        }
        let Some(compositor) = self.surface.compositor() else {
            return false;
        };
        let mut scene = SheetScene::new(&compositor, self.cache(session));
        scene.set_drawings(drawing_layer(session));
        self.surface.host(Some(scene.root()));
        *self.scene.borrow_mut() = Some(scene);
        true
    }

    fn refresh(&self) {
        self.refresh_sized(self.bounds().size());
    }

    /// Shows the worksheet as it is now in a window of a size.
    fn refresh_sized(&self, size: Size) {
        let Some(session) = self.session() else {
            return;
        };
        if size.width < 1.0 || size.height < 1.0 || !self.ensure_scene(&session) {
            return;
        }
        let (workbook, environment) = (session.workbook(), session.environment());
        let sheet = workbook.active_sheet;
        let Some(worksheet) = workbook.sheet(sheet) else {
            return;
        };
        let place = self.places.borrow().get(&sheet).copied();
        let split = worksheet.view.split;
        let mut place = place.unwrap_or_else(|| Place {
            main: Corner::at(worksheet.view.top_left),
            first: split.map_or_else(Corner::default, |split| Corner::at(split.top_left)),
            in_first: (false, false),
        });
        {
            let mut scene = self.scene.borrow_mut();
            let Some(scene) = scene.as_mut() else { return };
            let settings = SceneView {
                size,
                density: self.density(),
                zoom: f64::from(worksheet.view.zoom) / 100.0,
                scroll: place.main.scroll,
                second_scroll: place.first.scroll,
                in_first: place.in_first,
            };
            scene.set_problem_rules(session.problem_rules());
            scene.set_workbook(&workbook, sheet, &environment);
            scene.set_view(settings);
            // The cell at the corner stays there when sizes change.
            if let Some(view) = scene.view() {
                let has_first = |bands: usize, is_frozen: bool| bands > 1 && !is_frozen;
                let has_first = (has_first(view.columns.len(), view.is_frozen.1), has_first(view.rows.len(), view.is_frozen.0));
                place.in_first = (place.in_first.0 && has_first.0, place.in_first.1 && has_first.1);
                place.main = place.main.found_in(&view.sheet);
                place.first = place.first.found_in(&view.sheet);
                self.places.borrow_mut().insert(sheet, place);
                let (scroll, second_scroll) = (place.main.scroll, place.first.scroll);
                scene.set_view(SceneView { scroll, second_scroll, in_first: place.in_first, ..settings });
            }
        }
        self.update_scene();
        self.update_scroll_bars();
        self.overlay.invalidate_visual();
    }

    /// Brings the visuals up to date, and records what is next to them when there is time.
    fn update_scene(&self) {
        let overlay = self.scene_overlay();
        {
            let mut scene = self.scene.borrow_mut();
            let Some(scene) = scene.as_mut() else { return };
            scene.set_overlay(overlay);
            self.work.set(scene.update());
        }
        self.fetch_later();
    }

    /// Draws the selection and the frames again.
    fn update_overlay(&self) {
        self.update_scene();
        self.overlay.invalidate_visual();
    }

    fn fetch_later(&self) {
        if self.is_fetching.replace(true) {
            return;
        }
        let weak = self.to_ref().downgrade();
        Dispatcher::ui_thread().post_local(
            move || {
                let Some(this) = weak.upgrade() else { return };
                this.is_fetching.set(false);
                let has_more = this.scene.borrow_mut().as_mut().is_some_and(|scene| scene.prefetch(2));
                if has_more {
                    this.fetch_later();
                } else {
                    this.keep_place();
                    PartsAutomationPeer::refresh(&this);
                }
            },
            DispatcherPriority::BACKGROUND,
        );
    }

    /// Notes the first cell for the file.
    fn keep_place(&self) {
        let Some(session) = self.session() else {
            return;
        };
        let sheet = session.active_sheet();
        let Some(place) = self.places.borrow().get(&sheet).copied() else {
            return;
        };
        let (main, first) = (place.main.cell_ref(), place.first.cell_ref());
        let known = session.read_sheet(|_, sheet| (sheet.view.top_left, sheet.view.split.map(|split| split.top_left)));
        if known.is_some_and(|(top_left, split)| top_left != main || split.is_some_and(|split| split != first)) {
            session.keep_top_left(sheet, main, first);
        }
    }

    /// What the last update recorded, for measurements and tests.
    pub fn last_work(&self) -> ferroui_spreadsheet_rendering::Work {
        self.work.get()
    }

    fn update_colors(&self) {
        let solid = |brush: Option<Rc<dyn IBrush>>, usual: u32| {
            let color = brush.as_ref().and_then(|brush| brush.as_solid_color_brush()).map(|brush| brush.color().to_uint32());
            color.unwrap_or(usual)
        };
        let usual = Colors::default();
        let heading = solid(self.get_value(Self::heading_background_property()), usual.heading);
        let accent = solid(self.get_value(Self::accent_brush_property()), usual.accent);
        let heading_ink = solid(self.get_value(Self::heading_foreground_property()), usual.heading_ink);
        let is_dark = luminance(heading) < 0.5;
        let active = mix(heading, accent, if is_dark { 0.45 } else { 0.22 });
        let colors = Colors {
            outside: solid(self.background(), heading),
            heading,
            heading_ink,
            heading_line: solid(self.get_value(Self::heading_border_brush_property()), usual.heading_line),
            heading_active: active,
            heading_active_ink: if is_dark { 0xFFFF_FFFF } else { mix(accent, 0xFF00_0000, 0.15) },
            heading_selected: accent,
            heading_selected_ink: if luminance(accent) < 0.6 { 0xFFFF_FFFF } else { 0xFF00_0000 },
            accent,
            ..usual
        };
        if self.colors.replace(colors) == colors {
            return;
        }
        if let Some(session) = self.session().filter(|_| self.scene.borrow().is_some()) {
            let cache = self.cache(&session);
            if let Some(scene) = self.scene.borrow_mut().as_mut() {
                scene.set_cache(cache);
            }
            self.refresh();
        }
    }

    pub(crate) fn accent(&self) -> u32 {
        self.colors.get().accent
    }

    /// Everything that lies over the cells now.
    fn scene_overlay(&self) -> Overlay {
        let Some(session) = self.session() else {
            return Overlay::default();
        };
        let (selection, active) = (session.selection(), session.active_cell());
        let has_drawings = !self.selected_drawings.borrow().is_empty() || self.shows_chart_sheet();
        if let Some(editing) = self.editing.borrow().as_ref() {
            let is_here = editing.sheet == session.active_sheet();
            let frames = self.edit_frames(editing, &session);
            let selection = if is_here { vec![editing.range] } else { Vec::new() };
            return Overlay { selection, active: is_here.then_some(editing.cell), has_fill_handle: false, frames };
        }
        let mut frames = self.copied_frames(&session);
        frames.extend(self.drag_frames());
        let has_fill_handle = selection.len() == 1 && !has_drawings && !self.is_read_only.get();
        // With a drawing selected there is no cell that the keys are for.
        let selection = if has_drawings { Vec::new() } else { selection };
        Overlay { selection, active: (!has_drawings).then_some(active), has_fill_handle, frames }
    }

    /// The places of everything that is seen.
    pub fn layout(&self) -> Option<ViewLayout> {
        self.scene.borrow().as_ref()?.view().cloned()
    }

    fn sheet_layout(&self) -> Option<Rc<SheetLayout>> {
        self.scene.borrow().as_ref()?.view().map(|view| Rc::clone(&view.sheet))
    }

    /// Where a range is in the grid, also when it is outside of what is seen.
    pub fn place_of(&self, range: RangeRef) -> Option<Rect> {
        self.scene.borrow().as_ref()?.view().map(|view| view.place(range))
    }

    /// The cells that are seen, without those that do not scroll.
    pub fn visible_cells(&self) -> Option<RangeRef> {
        let scene = self.scene.borrow();
        let view = scene.as_ref()?.view()?;
        Some(view.visible(view.columns.len() - 1, view.rows.len() - 1))
    }

    /// What is at a point of the grid.
    pub fn hit(&self, point: Point) -> Option<Hit> {
        self.scene.borrow().as_ref()?.view().map(|view| view.hit(point))
    }

    fn read<T>(&self, read: impl FnOnce(&Workbook, &ferroui_spreadsheet_core::Worksheet) -> T) -> Option<T> {
        self.session()?.read_sheet(read)
    }

    fn set_cursor_type(&self, cursor: StandardCursorType) {
        if self.cursor.replace(Some(cursor)) != Some(cursor) {
            self.set_cursor(Some(Cursor::new(cursor)));
        }
    }

    // Scrolling

    fn place(&self) -> Option<(SheetId, Place)> {
        let sheet = self.session()?.active_sheet();
        Some((sheet, self.places.borrow().get(&sheet).copied().unwrap_or_default()))
    }

    /// Scrolls to a position in device pixels: in a split window the part that is clicked in.
    fn scroll_to_pixels(&self, scroll: (i64, i64)) {
        if let Some((_, place)) = self.place() {
            self.scroll_part(place.in_first, scroll);
        }
    }

    /// Scrolls a part of a split window: `in_first` is for those in front of and above the lines.
    fn scroll_part(&self, in_first: (bool, bool), scroll: (i64, i64)) {
        let Some((sheet, mut place)) = self.place() else {
            return;
        };
        let Some(layout) = self.sheet_layout() else {
            return;
        };
        let (columns, rows) = (&layout.columns, &layout.rows);
        let mut most = (columns.end() - 1, rows.end() - 1);
        if self.shows_chart_sheet() {
            most = (self.beyond_page(columns, false), self.beyond_page(rows, true));
        }
        let scroll = (scroll.0.clamp(0, most.0), scroll.1.clamp(0, most.1));
        let cell = (columns.at(scroll.0), rows.at(scroll.1));
        let part = |start: i64, size: i32, at: i64| {
            if size > 0 {
                (at - start) as f64 / f64::from(size)
            } else {
                0.0
            }
        };
        let part =
            (part(columns.start(cell.0), columns.size(cell.0), scroll.0), part(rows.start(cell.1), rows.size(cell.1), scroll.1));
        if place.scroll_of(in_first) == scroll {
            return;
        }
        let corner = if in_first.0 { &mut place.first } else { &mut place.main };
        (corner.scroll.0, corner.cell.0, corner.part.0) = (scroll.0, cell.0, part.0);
        let corner = if in_first.1 { &mut place.first } else { &mut place.main };
        (corner.scroll.1, corner.cell.1, corner.part.1) = (scroll.1, cell.1, part.1);
        self.places.borrow_mut().insert(sheet, place);
        if let Some(scene) = self.scene.borrow_mut().as_mut() {
            let (scroll, second_scroll) = (place.main.scroll, place.first.scroll);
            scene.set_view(SceneView { scroll, second_scroll, ..scene.settings() });
        }
        self.update_scene();
        self.update_scroll_bars();
        self.overlay.invalidate_visual();
        self.place_cell_box();
    }

    /// Scrolls by a distance on the screen. Says whether there was something to scroll.
    pub fn scroll_by(&self, delta: Vector) -> bool {
        self.place().is_some_and(|(_, place)| self.scroll_part_by(place.in_first, delta))
    }

    /// Scrolls the part of a split window that is at a point.
    fn scroll_by_at(&self, delta: Vector, at: Point) -> bool {
        self.layout().is_some_and(|view| self.scroll_part_by(view.pane_at(at), delta))
    }

    fn scroll_part_by(&self, in_first: (bool, bool), delta: Vector) -> bool {
        let Some((_, place)) = self.place() else {
            return false;
        };
        let scroll = place.scroll_of(in_first);
        let density = self.density();
        let is_mirrored = self.read(|_, sheet| sheet.view.right_to_left) == Some(true);
        let across = (delta.x * density).round() as i64 * if is_mirrored { -1 } else { 1 };
        self.scroll_part(in_first, (scroll.0 + across, scroll.1 + (delta.y * density).round() as i64));
        self.place().is_some_and(|(_, now)| now.scroll_of(in_first) != scroll)
    }

    /// Scrolls so that a range is seen.
    pub fn show_range(&self, range: RangeRef) {
        if self.scene.borrow().is_none() {
            self.update_layout();
        }
        let scroll = self.scene.borrow().as_ref().and_then(|scene| scene.view().map(|view| view.scroll_to(range)));
        if let Some(scroll) = scroll {
            self.scroll_to_pixels(scroll);
        }
    }

    /// Scrolls so that a cell is at the corner.
    pub fn show_at_corner(&self, cell: CellRef) {
        if let Some(layout) = self.sheet_layout() {
            self.scroll_to_pixels((layout.columns.start(cell.column), layout.rows.start(cell.row)));
        }
    }

    /// Takes the scroll bars that the control around the grid has for it.
    pub fn set_scroll_bars(&self, horizontal: Option<&Ref<ScrollBar>>, vertical: Option<&Ref<ScrollBar>>) {
        let mut events = Vec::new();
        for (is_vertical, bar) in [(false, horizontal), (true, vertical)] {
            let Some(bar) = bar else { continue };
            let weak = self.to_ref().downgrade();
            events.push(bar.scroll(move |e| {
                if let Some(this) = weak.upgrade() {
                    this.scroll_from_bar(is_vertical, e.scroll_event_type(), e.new_value());
                }
            }));
        }
        *self.bar_events.borrow_mut() = events;
        *self.bars.borrow_mut() = [horizontal.cloned(), vertical.cloned()];
        self.update_scroll_bars();
    }

    fn scroll_from_bar(&self, is_vertical: bool, kind: ScrollEventType, value: f64) {
        let Some((_, place)) = self.place() else {
            return;
        };
        let Some(layout) = self.sheet_layout() else {
            return;
        };
        let scroll = place.scroll();
        let (track, now) = if is_vertical { (&layout.rows, scroll.1) } else { (&layout.columns, scroll.0) };
        // The arrows go on beyond the cells with content.
        let to = match kind {
            ScrollEventType::SmallIncrement => track.end_of(track.at(now)),
            ScrollEventType::SmallDecrement if track.start(track.at(now)) < now => track.start(track.at(now)),
            ScrollEventType::SmallDecrement => track.start(track.at((now - 1).max(0))),
            ScrollEventType::LargeIncrement => now + self.page_length(is_vertical),
            ScrollEventType::LargeDecrement => now - self.page_length(is_vertical),
            _ => value.round() as i64,
        };
        self.scroll_to_pixels(if is_vertical { (scroll.0, to) } else { (to, scroll.1) });
    }

    /// How far a chart sheet can be scrolled: until its end is at that of the window.
    fn beyond_page(&self, track: &Track, is_vertical: bool) -> i64 {
        (track.end() - self.page_length(is_vertical)).max(0)
    }

    fn page_length(&self, is_vertical: bool) -> i64 {
        let scene = self.scene.borrow();
        let Some(view) = scene.as_ref().and_then(SheetScene::view) else {
            return 1;
        };
        let (across, down) = view.scrolled();
        if is_vertical { down } else { across }.length.max(1)
    }

    fn update_scroll_bars(&self) {
        let bars = self.bars.borrow().clone();
        if bars.iter().all(Option::is_none) {
            return;
        }
        let Some((_, place)) = self.place() else {
            return;
        };
        let Some(view) = self.layout() else { return };
        let is_chart = self.shows_chart_sheet();
        let used = self.read(|_, sheet| sheet.cells.formatted_range()).flatten();
        let used = used.map_or((0, 0), |used| (used.end.column, used.end.row));
        let (scroll, (across, down)) = (place.scroll(), view.scrolled());
        for (bar, track, (bands, is_frozen, band), used, now) in [
            (&bars[0], &view.sheet.columns, (&view.columns, view.is_frozen.1, across), used.0, scroll.0),
            (&bars[1], &view.sheet.rows, (&view.rows, view.is_frozen.0, down), used.1, scroll.1),
        ] {
            let Some(bar) = bar else { continue };
            let first = if bands.len() > 1 && is_frozen { band.origin.min(bands[0].length) } else { 0 };
            let length = band.length.max(1);
            // Some room behind the content, and never less than what is seen now.
            let more = if is_chart { 0 } else { length / 4 };
            let most = (track.end_of(used) + more - length).max(now).clamp(first, track.end());
            bar.set_minimum(first as f64);
            bar.set_maximum(most as f64);
            bar.set_viewport_size(length as f64);
            bar.set_value(RangeBase::value_property(), now.max(first) as f64);
        }
    }

    // Zooming

    /// The zoom in percent.
    pub fn zoom_percent(&self) -> u32 {
        (self.zoom() * 100.0).round() as u32
    }

    pub fn set_zoom_percent(&self, percent: u32) {
        let size = self.bounds().size();
        self.zoom_at(f64::from(percent), Point::new(size.width / 2.0, size.height / 2.0));
    }

    /// Zooms so that the cell at a point stays there.
    pub(crate) fn zoom_at(&self, percent: f64, point: Point) {
        let Some(session) = self.session() else {
            return;
        };
        let percent = (percent.round() as i64).clamp(i64::from(MIN_ZOOM), i64::from(MAX_ZOOM)) as u32;
        if percent == self.zoom_percent() {
            return;
        }
        let under = self.part_at(point);
        session.change_view(|view| (view.zoom, view.fits_window) = (percent, false));
        let (Some(((column, x), (row, y))), Some(view), Some((_, place))) = (under, self.layout(), self.place()) else {
            return;
        };
        let along =
            |track: &Track, index: u32, part: f64| track.start(index) + (f64::from(track.size(index)) * part).round() as i64;
        let (left, top) = (along(&view.sheet.columns, column, x), along(&view.sheet.rows, row, y));
        let pixels = view.to_pixels(point);
        let in_first = view.pane_at(point);
        let in_band = |bands: &[Band], is_first: bool, at: i64| {
            let band = if is_first { bands.first() } else { bands.last() };
            band.filter(|band| at >= band.at).map(|band| at - band.at)
        };
        let scroll = place.scroll_of(in_first);
        let scroll = (
            in_band(&view.columns, in_first.0, pixels.0).map_or(scroll.0, |at| left - at),
            in_band(&view.rows, in_first.1, pixels.1).map_or(scroll.1, |at| top - at),
        );
        self.scroll_part(in_first, scroll);
        self.raise_state();
    }

    /// The column and the row at a point, and where in them it is.
    #[allow(clippy::type_complexity)]
    fn part_at(&self, point: Point) -> Option<((u32, f64), (u32, f64))> {
        let scene = self.scene.borrow();
        let scene = scene.as_ref()?;
        let layout = &scene.view()?.sheet;
        let (x, y) = scene.to_sheet(point)?;
        let along = |track: &Track, at: i64| {
            let index = track.at(at.max(0));
            (index, (at.max(0) - track.start(index)) as f64 / f64::from(track.size(index).max(1)))
        };
        Some((along(&layout.columns, x), along(&layout.rows, y)))
    }

    /// Zooms so that the selected cells fill the window.
    pub fn zoom_to_selection(&self) {
        let Some(session) = self.session() else {
            return;
        };
        if self.shows_chart_sheet() {
            session.change_view(|view| view.fits_window = true);
            self.raise_state();
            return;
        }
        let (Some(layout), Some(view)) = (self.sheet_layout(), self.layout()) else {
            return;
        };
        let Some(range) = session.selection().last().copied() else {
            return;
        };
        let [left, top, right, bottom] = layout.pixels(range);
        let room = ((view.size.0 - view.headings.0) as f64, (view.size.1 - view.headings.1) as f64);
        let factor = (room.0 / (right - left).max(1) as f64).min(room.1 / (bottom - top).max(1) as f64);
        let percent = (self.zoom() * 100.0 * factor).floor().clamp(f64::from(MIN_ZOOM), f64::from(MAX_ZOOM));
        session.change_view(|view| view.zoom = percent as u32);
        self.show_at_corner(range.start);
        self.raise_state();
    }
}

/// What draws the drawings of a workbook on the screen: with what is missing in diagrams.
fn drawing_layer(session: &SpreadsheetSession) -> DrawingLayer {
    let mut layer = DrawingLayer::new(&session.source());
    layer.shows_prompts = true;
    layer
}

pub(crate) fn luminance(color: u32) -> f64 {
    let part = |shift: u32| f64::from((color >> shift) & 0xFF) / 255.0;
    0.299 * part(16) + 0.587 * part(8) + 0.114 * part(0)
}

/// A color with a part of another one.
fn mix(color: u32, other: u32, part: f64) -> u32 {
    let mixed = |shift: u32| {
        let (one, two) = (f64::from((color >> shift) & 0xFF), f64::from((other >> shift) & 0xFF));
        ((one + (two - one) * part).round() as u32) << shift
    };
    0xFF00_0000 | mixed(16) | mixed(8) | mixed(0)
}
