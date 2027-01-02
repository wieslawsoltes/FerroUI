//! The control that edits a document: the pages in a scrolling area that zooms, with rulers.

use crate::canvas::{WordCanvas, MARGIN};
use crate::commands::WordCommand;
use crate::flyouts::WordFlyout;
use crate::mini_bar::MiniBar;
use crate::panes::{Pane, WordPane};
use crate::print::WordPrintOptions;
use crate::ruler::WordRuler;
use crate::session::{SessionChange, WordSession, WordView};
use crate::split::{Split, SplitParts};
use ferroui_base::input::gesture_recognizers::{GestureRecognizer, PinchGestureRecognizer};
use ferroui_base::input::{
    InputElement, InputElementImpl, KeyModifiers, PinchEventArgs, PointerDeltaEventArgs,
};
use ferroui_base::interactivity::{InteractiveImpl, RoutingStrategies};
use ferroui_base::layout::{LayoutableImpl, Orientation};
use ferroui_base::reactive::{Disposable, IDisposable, Subscription};
use ferroui_base::utilities::HandlerList;
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_properties, instantiate, FerroObjectImpl,
    FerroObjectImplExt, FerroProperty, FerroPropertyChangedEventArgs, Point, Ref, Size,
    StyledElementImpl, StyledProperty, Vector, VisualImpl,
};
use ferroui_controls::primitives::{
    TemplateAppliedEventArgs, TemplatedControl, TemplatedControlImpl, TemplatedControlImplExt,
};
use ferroui_controls::{Border, Button, ControlImpl, Grid, ScrollViewer};
use ferroui_controls_office::PaletteColor;
use ferroui_controls_spreadsheet::SpreadsheetEditor;
use ferroui_openxml::{Element, Ns};
use ferroui_word_model::{Document, FontRef, RunProps};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// The smallest and the largest zoom factor, which are those of Word.
pub const MIN_ZOOM_FACTOR: f64 = 0.1;
pub const MAX_ZOOM_FACTOR: f64 = 5.0;
/// What one notch of the wheel with Control held multiplies the zoom by.
const WHEEL_ZOOM_STEP: f64 = 1.1;

/// What decides the zoom.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ZoomMode {
    /// It stays as it was set.
    #[default]
    Fixed,
    /// A page is as wide as the control.
    PageWidth,
    /// The text of a page is as wide as the control.
    TextWidth,
    /// A whole page is seen, or as many side by side as the arrangement of the pages says.
    WholePage,
}

impl ZoomMode {
    /// The zoom that a document was saved with.
    fn of(document: &Document) -> Option<(f64, Self)> {
        let zoom = document.settings.element("zoom")?;
        let mode = match zoom.attr_ns(Ns::W, "val") {
            Some("fullPage") => Self::WholePage,
            Some("bestFit") => Self::PageWidth,
            Some("textFit") => Self::TextWidth,
            _ => Self::Fixed,
        };
        // Strict files write a sign for percent.
        let percent = zoom.attr_ns(Ns::W, "percent").unwrap_or_default();
        let percent: f64 = percent.trim_end_matches('%').parse().unwrap_or(0.0);
        let zoom = if percent > 0.0 { percent / 100.0 } else { 1.0 };
        Some((zoom, mode))
    }

    /// Notes the zoom in the settings of a document for its file.
    pub(crate) fn note_in(self, zoom: f64, document: &mut Document) {
        let percent = (zoom * 100.0).round();
        let name = match self {
            Self::Fixed => None,
            Self::WholePage => Some("fullPage"),
            Self::PageWidth => Some("bestFit"),
            Self::TextWidth => Some("textFit"),
        };
        if Self::of(document)
            .is_some_and(|(known, mode)| mode == self && (known * 100.0).round() == percent)
        {
            return;
        }
        let mut element = Element::new(Ns::W, "zoom");
        if let Some(name) = name {
            element.set_attr(Ns::W, "val", name);
        }
        element.set_attr(Ns::W, "percent", percent.to_string());
        Arc::make_mut(&mut document.settings).set("zoom", Some(element));
    }
}

#[derive(Default)]
struct Parts {
    /// Where the panes on the left, on the right and under the pages are.
    panes: [Option<Ref<Border>>; 3],
    scroll_viewer: Option<Ref<ScrollViewer>>,
    horizontal: Option<Ref<WordRuler>>,
    vertical: Option<Ref<WordRuler>>,
    /// Go to the screen before and to the next one.
    turns: [Option<Ref<Button>>; 2],
    split: SplitParts,
}

/// Edits the document of a [`WordSession`]. Control and the wheel zoom at the pointer.
#[repr(C)]
pub struct WordEditor {
    base: TemplatedControl,
    canvas: Ref<WordCanvas>,
    split: Split,
    /// How far apart two fingers were at the last change, from where they began.
    pinch: Cell<f64>,
    parts: RefCell<Parts>,
    /// The open panes on the left and on the right.
    panes: RefCell<[Option<Rc<Pane>>; 3]>,
    /// The widths of the panes at the sides, and the height of the one below.
    pane_sizes: [Rc<Cell<f64>>; 3],
    changes: RefCell<Option<Subscription>>,
    mode: Cell<ZoomMode>,
    /// The view that is shown, and the zoom from before the screens for reading, which have one of
    /// their own.
    view: Cell<WordView>,
    zoom_before: Cell<(ZoomMode, f64)>,
    is_fitting: Cell<bool>,
    /// The zoom is changed by a gesture, so the pages are recorded again only after it.
    is_zooming: Cell<bool>,
    /// The color that was chosen last in each palette.
    last_colors: RefCell<Vec<(WordFlyout, PaletteColor)>>,
    status_handlers: Rc<HandlerList<dyn Fn()>>,
    move_handlers: Rc<HandlerList<dyn Fn()>>,
    /// The page that was seen last.
    seen: Cell<usize>,
    print_options: RefCell<WordPrintOptions>,
    /// A dialog of the editor is open.
    open_dialogs: Cell<usize>,
    /// The small bar beside the selected text, and what lets it wait.
    mini_bar: RefCell<Option<Rc<MiniBar>>>,
    mini_timer: RefCell<Option<Subscription>>,
}

ferro_class!(WordEditor: TemplatedControl);
ferroui_base::ferro_class_info!(WordEditor {
    new: WordEditor::new,
    markup: {
        namespace: "FerroUI.Controls",
        attributes: [
            TemplatePart("PART_ScrollViewer", type(Ref<ScrollViewer>)),
            TemplatePart("PART_Views", type(Ref<Grid>)),
            TemplatePart("PART_SplitEdge", type(Ref<Border>)),
            TemplatePart("PART_SecondScrollViewer", type(Ref<ScrollViewer>)),
            TemplatePart("PART_HorizontalRuler", type(Ref<WordRuler>)),
            TemplatePart("PART_VerticalRuler", type(Ref<WordRuler>)),
            TemplatePart("PART_LeftPane", type(Ref<Border>)),
            TemplatePart("PART_RightPane", type(Ref<Border>)),
            TemplatePart("PART_PreviousScreen", type(Ref<Button>)),
            TemplatePart("PART_NextScreen", type(Ref<Button>)),
        ],
    },
});
ferro_impl_classes!(WordEditor: StyledElementImpl, InteractiveImpl, LayoutableImpl, VisualImpl);
ferro_impl_classes!(WordEditor: ControlImpl, InputElementImpl);

ferro_properties! {
    impl WordEditor {
        /// The size of the pages on the screen; 1 is their real size.
        pub fn zoom_factor_property() -> StyledProperty<f64> {
            FerroProperty::register::<WordEditor, _>("ZoomFactor", 1.0)
        }

        /// Whether the document can be looked at and copied from, but not changed.
        pub fn is_read_only_property() -> StyledProperty<bool> {
            FerroProperty::register::<WordEditor, _>("IsReadOnly", false)
        }

        /// Whether the rulers have centimeters in place of inches.
        pub fn is_metric_property() -> StyledProperty<bool> {
            FerroProperty::register::<WordEditor, _>("IsMetric", false)
        }

        /// Whether text that is selected with the pointer gets a small tool bar beside it.
        pub fn shows_mini_bar_property() -> StyledProperty<bool> {
            FerroProperty::register::<WordEditor, _>("ShowsMiniBar", true)
        }
    }
}

impl FerroObjectImpl for WordEditor {
    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);
        let property = change.property();
        if property == Self::zoom_factor_property().as_property() {
            if !this.is_fitting.get() {
                this.mode.set(ZoomMode::Fixed);
            }
            for canvas in this.canvases() {
                canvas.set_zoom(this.zoom_factor(), this.is_zooming.get());
            }
            this.note_zoom();
            this.invalidate_rulers();
            this.raise_status();
        } else if property == Self::is_read_only_property().as_property() {
            for canvas in this.canvases() {
                canvas.set_is_read_only(this.is_read_only());
            }
            this.raise_status();
        } else if property == Self::is_metric_property().as_property() {
            this.invalidate_rulers();
        }
    }
}

impl TemplatedControlImpl for WordEditor {
    fn on_apply_template(this: &Self, e: &TemplateAppliedEventArgs) {
        Self::parent_on_apply_template(this, e);
        if let Some(old) = this.parts.borrow_mut().scroll_viewer.take() {
            old.set_content(None);
        }
        this.parts.borrow().split.clear();
        for place in this.parts.borrow().panes.iter().flatten() {
            place.set_child(None);
        }
        let parts = Parts {
            panes: ["PART_LeftPane", "PART_RightPane", "PART_BottomPane"]
                .map(|name| e.name_scope().find_as::<Border>(name)),
            scroll_viewer: e.name_scope().find_as::<ScrollViewer>("PART_ScrollViewer"),
            horizontal: e.name_scope().find_as::<WordRuler>("PART_HorizontalRuler"),
            vertical: e.name_scope().find_as::<WordRuler>("PART_VerticalRuler"),
            turns: ["PART_PreviousScreen", "PART_NextScreen"]
                .map(|name| e.name_scope().find_as::<Button>(name)),
            split: SplitParts::find(e.name_scope()),
        };
        for (button, forward) in parts.turns.iter().zip([false, true]) {
            let Some(button) = button else { continue };
            button.set_is_visible(this.view.get() == WordView::Read);
            let canvas = this.canvas.downgrade();
            button.click(move |_, _| {
                if let Some(canvas) = canvas.upgrade() {
                    canvas.turn_screen(forward);
                }
            });
        }
        if let Some(viewer) = &parts.scroll_viewer {
            viewer.set_content(Some(Rc::new(this.canvas.clone())));
        }
        for viewer in parts.scroll_viewer.iter().chain(parts.split.viewer()) {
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
        for (ruler, orientation) in [
            (&parts.horizontal, Orientation::Horizontal),
            (&parts.vertical, Orientation::Vertical),
        ] {
            if let Some(ruler) = ruler {
                ruler.attach(&editor, orientation);
            }
        }
        *this.parts.borrow_mut() = parts;
        this.place_split();
        this.update_rulers();
        this.place_panes();
        this.fit();
    }
}

impl WordEditor {
    fn static_constructor() {
        // Before the scrolling area has it.
        InputElement::pointer_wheel_changed_event()
            .add_class_handler_with::<WordEditor>(
                |this, e| {
                    let keys = KeyModifiers::CONTROL | KeyModifiers::META;
                    if e.key_modifiers().intersects(keys) && e.delta().y != 0.0 {
                        let at = e.get_position(Some(this));
                        if let Some((canvas, at)) = this.canvas_at(at) {
                            this.zoom_in_view(canvas, WHEEL_ZOOM_STEP.powf(e.delta().y), at);
                        }
                        e.set_handled(true);
                    }
                },
                RoutingStrategies::TUNNEL,
                false,
            )
            .detach();
        InputElement::pinch_event()
            .add_class_handler::<WordEditor>(|this, e: &PinchEventArgs| {
                this.pinched(e.scale(), e.scale_origin());
                e.set_handled(true);
            })
            .detach();
        InputElement::pinch_ended_event()
            .add_class_handler::<WordEditor>(|this, _| this.pinch.set(1.0))
            .detach();
        InputElement::pointer_touch_pad_gesture_magnify_event()
            .add_class_handler::<WordEditor>(|this, e: &PointerDeltaEventArgs| {
                let factor = (1.0 + e.delta().x + e.delta().y).clamp(0.5, 2.0);
                if let Some((canvas, at)) = this.canvas_at(e.get_position(Some(this))) {
                    this.zoom_in_view(canvas, factor, at);
                }
                e.set_handled(true);
            })
            .detach();
    }

    /// Two fingers, which are as far from each other as `scale` says.
    fn pinched(&self, scale: f64, middle: Point) {
        let factor = scale / self.pinch.replace(scale);
        let place = self.canvas_at(middle);
        if let Some((canvas, at)) = place.filter(|_| factor.is_finite() && factor > 0.0) {
            self.zoom_in_view(canvas, factor, at);
        }
    }

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: TemplatedControl::construct(),
            pinch: Cell::new(1.0),
            canvas: WordCanvas::new(),
            split: Split::default(),
            parts: RefCell::default(),
            panes: RefCell::default(),
            pane_sizes: [260.0, 300.0, 230.0].map(|size| Rc::new(Cell::new(size))),
            changes: RefCell::default(),
            mode: Cell::default(),
            is_fitting: Cell::new(false),
            is_zooming: Cell::new(false),
            view: Cell::default(),
            zoom_before: Cell::new((ZoomMode::Fixed, 1.0)),
            last_colors: RefCell::default(),
            status_handlers: Rc::new(HandlerList::new()),
            move_handlers: Rc::new(HandlerList::new()),
            seen: Cell::new(0),
            print_options: RefCell::default(),
            open_dialogs: Cell::new(0),
            mini_bar: RefCell::default(),
            mini_timer: RefCell::default(),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.connect_canvas(&this.canvas);
        // Here and not at the pages, which move below the fingers.
        let pinch = PinchGestureRecognizer::new();
        this.gesture_recognizers()
            .add(pinch.upcast::<GestureRecognizer>());
        this
    }

    /// Hears of everything that happens in a view.
    pub(crate) fn connect_canvas(&self, canvas: &Ref<WordCanvas>) {
        let (weak, own) = (self.to_ref().downgrade(), canvas.downgrade());
        canvas.moved(move || {
            let Some((this, own)) = weak.upgrade().zip(own.upgrade()) else {
                return;
            };
            if !this.is_current(&own) {
                return;
            }
            this.invalidate_rulers();
            let page = own.current_page();
            if this.seen.replace(page) != page {
                this.raise_status();
            }
            for (_, handler) in this.move_handlers.snapshot().iter() {
                handler();
            }
        });
        let weak = self.to_ref().downgrade();
        let tool = canvas.tool_changed(move || {
            if let Some(this) = weak.upgrade() {
                this.raise_status();
            }
        });
        tool.detach();
        let weak = self.to_ref().downgrade();
        canvas.set_open_handler(Some(Rc::new(move || {
            if let Some(this) = weak.upgrade() {
                let is_diagram = this.session().is_some_and(|session| session.has_diagram());
                let pane = match is_diagram {
                    true => WordPane::DiagramText,
                    false => WordPane::Format,
                };
                this.show_pane(pane, true);
            }
        })));
        self.connect_menus(canvas);
        self.connect_mini_bar(canvas);
    }

    /// Calls a handler when the pages are at other places or at another zoom, in the view that
    /// the user works in.
    pub fn moved(&self, handler: impl Fn() + 'static) {
        self.move_handlers.add(Rc::new(handler));
    }

    /// Calls a handler each time the buttons of an application can show something else: after a
    /// change of the document, the selection, the options, the zoom, the tool or the page that is
    /// seen.
    pub fn status_changed(&self, handler: impl Fn() + 'static) -> Subscription {
        let handlers = Rc::clone(&self.status_handlers);
        let token = handlers.add(Rc::new(handler));
        let disposable: Rc<dyn IDisposable> = Disposable::create(move || {
            handlers.remove(token);
        });
        disposable.into()
    }

    pub(crate) fn raise_status(&self) {
        for (_, handler) in self.status_handlers.snapshot().iter() {
            handler();
        }
    }

    /// How the document is printed, and exported to PDF.
    pub fn print_options(&self) -> WordPrintOptions {
        self.print_options.borrow().clone()
    }

    pub fn set_print_options(&self, options: WordPrintOptions) {
        *self.print_options.borrow_mut() = options;
    }

    /// Whether one of the dialogs of the editor is open. The keys of commands are for it then.
    pub fn has_dialog(&self) -> bool {
        self.open_dialogs.get() > 0
    }

    pub(crate) fn count_dialog(&self, is_open: bool) {
        let count = self.open_dialogs.get();
        let count = if is_open {
            count + 1
        } else {
            count.saturating_sub(1)
        };
        self.open_dialogs.set(count);
    }

    pub(crate) fn last_colors(&self) -> &RefCell<Vec<(WordFlyout, PaletteColor)>> {
        &self.last_colors
    }

    /// The part that is edited, with its tools. In a split editor it is the view that the user
    /// works in.
    pub fn canvas(&self) -> &Ref<WordCanvas> {
        self.lower_canvas().unwrap_or(&self.canvas)
    }

    pub(crate) fn first_canvas(&self) -> &Ref<WordCanvas> {
        &self.canvas
    }

    pub(crate) fn split(&self) -> &Split {
        &self.split
    }

    pub(crate) fn split_parts<T>(&self, read: impl FnOnce(&SplitParts) -> T) -> T {
        read(&self.parts.borrow().split)
    }

    pub fn session(&self) -> Option<Rc<WordSession>> {
        self.canvas.session()
    }

    /// Edits the document of a session, or nothing.
    pub fn set_session(&self, session: Option<&Rc<WordSession>>) {
        *self.changes.borrow_mut() = None;
        for canvas in self.canvases() {
            canvas.set_session(session);
        }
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

    /// Opens what a command needs before it can do something.
    pub(crate) fn ask_for(&self, command: WordCommand) -> bool {
        match command {
            WordCommand::New => self.new_document(),
            WordCommand::Open => self.open_file(),
            WordCommand::Save => self.save_file(false),
            WordCommand::SaveAs => self.save_file(true),
            WordCommand::Print => self.print(None),
            WordCommand::ExportPdf => self.export_pdf(),
            WordCommand::ZoomIn => self.zoom_to_step(true),
            WordCommand::ZoomOut => self.zoom_to_step(false),
            WordCommand::Zoom100 => {
                self.set_zoom_mode(ZoomMode::Fixed);
                self.set_zoom_factor(1.0);
                true
            }
            WordCommand::SplitWindow => {
                let was_split = self.is_split();
                self.set_is_split(!was_split);
                self.is_split() != was_split
            }
            WordCommand::NextPane => self.focus_next(),
            WordCommand::ZoomPageWidth => self.toggle_zoom_mode(ZoomMode::PageWidth),
            WordCommand::ZoomWholePage => self.toggle_zoom_mode(ZoomMode::WholePage),
            WordCommand::InsertPicture | WordCommand::ChangePicture | WordCommand::NodePicture => {
                self.choose_picture(command)
            }
            WordCommand::SaveAsPicture => self.save_picture(),
            WordCommand::InsertObject | WordCommand::ReplaceObject => self.choose_object(command),
            WordCommand::SaveObject => self.save_object(),
            WordCommand::InsertFile => self.choose_document(|this, _, document| {
                if let Some(session) = this.session() {
                    session.insert_document(document);
                }
            }),
            WordCommand::RecipientsFromFile => self.choose_recipients(),
            WordCommand::RecipientsOfDocument => self.use_recipients_of_document(),
            WordCommand::CheckMerge => self.check_merge(),
            WordCommand::Find => self.show_pane(WordPane::Navigation, true),
            WordCommand::Replace => self.show_pane(WordPane::Replace, true),
            WordCommand::GoTo => self.show_pane(WordPane::GoTo, true),
            WordCommand::NewComment => {
                let is_open = self.show_pane(WordPane::Comments, true);
                if let Some(pane) = self.pane(WordPane::Comments) {
                    pane.run(command);
                }
                is_open
            }
            _ => match WordPane::of(command) {
                Some(pane) => {
                    let view = self.session().map(|session| session.view_options());
                    let is_open = view.is_some_and(|view| view.is_pane_open(pane));
                    self.show_pane(pane, !is_open)
                }
                None => self.open_dialog(command),
            },
        }
    }

    /// Opens a pane beside the pages and moves the focus into it, or closes it.
    pub fn show_pane(&self, pane: WordPane, is_open: bool) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let mut view = session.view_options();
        view.set_pane(pane, is_open);
        session.set_view_options(view);
        if let Some(pane) = self.pane(pane) {
            pane.focus();
        }
        true
    }

    pub(crate) fn pane(&self, kind: WordPane) -> Option<Rc<Pane>> {
        let panes = self.panes.borrow();
        let mut open = panes.iter().flatten();
        open.find(|pane| pane.kind == kind).cloned()
    }

    /// The cells with the data of the selected chart, while they are shown.
    pub fn chart_data_editor(&self) -> Option<Ref<SpreadsheetEditor>> {
        self.pane(WordPane::ChartData)?.cells()
    }

    /// Opens and closes the panes as the options of the session say.
    fn update_panes(&self, is_new: bool) {
        let view = self.session().map(|session| session.view_options());
        let wanted = view.map_or([None; 3], |view| view.panes());
        let mut is_other = false;
        for (side, wanted) in wanted.into_iter().enumerate() {
            let known = self.panes.borrow()[side].as_ref().map(|pane| pane.kind);
            if known == wanted && !(is_new && known.is_some()) {
                continue;
            }
            is_other = true;
            let old = self.panes.borrow_mut()[side].take();
            if let Some(old) = old {
                old.close();
            }
            let size = &self.pane_sizes[side];
            let new = wanted.and_then(|kind| Pane::open(&self.to_ref(), kind, size));
            self.panes.borrow_mut()[side] = new;
        }
        if is_other {
            self.place_panes();
        }
    }

    fn place_panes(&self) {
        let parts = self.parts.borrow();
        for (place, pane) in parts.panes.iter().zip(self.panes.borrow().iter()) {
            let Some(place) = place else { continue };
            place.set_child(pane.as_ref().map(|pane| pane.view.clone()));
            place.set_is_visible(pane.is_some());
        }
    }

    /// Runs a command, as its key does.
    pub fn run(&self, command: WordCommand) -> bool {
        self.canvas().run(command)
    }

    fn on_changed(&self, change: SessionChange) {
        if change.options || change.reset {
            self.update_view();
            self.update_rulers();
            self.update_panes(change.reset);
        }
        if change.reset {
            self.hide_mini_bar();
            for (_, viewer) in self.viewers() {
                viewer.set_offset(Vector::default());
            }
        }
        if change.reset || change.document || change.options {
            self.fit();
        }
        self.update_mini_bar();
        self.invalidate_rulers();
        self.raise_status();
    }

    pub fn zoom_factor(&self) -> f64 {
        let zoom = self.get_value(Self::zoom_factor_property());
        zoom.clamp(MIN_ZOOM_FACTOR, MAX_ZOOM_FACTOR)
    }

    pub fn set_zoom_factor(&self, value: f64) {
        let value = value.clamp(MIN_ZOOM_FACTOR, MAX_ZOOM_FACTOR);
        self.set_value(Self::zoom_factor_property(), value);
    }

    pub fn zoom_mode(&self) -> ZoomMode {
        self.mode.get()
    }

    /// Lets the zoom follow the size of the control. A zoom by hand ends it.
    pub fn set_zoom_mode(&self, mode: ZoomMode) {
        self.mode.set(mode);
        self.fit();
        self.note_zoom();
        self.raise_status();
    }

    /// Shows the pages as large as they were when the document was saved.
    pub fn restore_zoom(&self) {
        let saved = self.session();
        let saved = saved.and_then(|session| session.read(|of| ZoomMode::of(of.document())));
        if let Some((zoom, mode)) = saved.filter(|_| self.canvas.view() != WordView::Read) {
            self.set_zoom_factor(zoom);
            self.set_zoom_mode(mode);
        }
    }

    /// Files have the zoom that their document was seen with.
    fn note_zoom(&self) {
        if self.canvas.view() == WordView::Read {
            return;
        }
        if let Some(session) = self.session() {
            session.note_zoom(self.zoom_factor(), self.mode.get());
        }
    }

    fn toggle_zoom_mode(&self, mode: ZoomMode) -> bool {
        let is_on = self.mode.get() == mode;
        self.set_zoom_mode(if is_on { ZoomMode::Fixed } else { mode });
        true
    }

    /// Goes to the next ten percent.
    fn zoom_to_step(&self, larger: bool) -> bool {
        let now = self.zoom_factor();
        let step = now * 10.0;
        let next = if larger {
            (step + 1.01).floor()
        } else {
            (step - 0.01).ceil() - 1.0
        };
        let next = (next / 10.0).clamp(MIN_ZOOM_FACTOR, MAX_ZOOM_FACTOR);
        self.zoom_by(next / now);
        next != now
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

    pub fn shows_mini_bar(&self) -> bool {
        self.get_value(Self::shows_mini_bar_property())
    }

    pub fn set_shows_mini_bar(&self, value: bool) {
        self.set_value(Self::shows_mini_bar_property(), value);
    }

    pub(crate) fn mini_bar(&self) -> &RefCell<Option<Rc<MiniBar>>> {
        &self.mini_bar
    }

    pub(crate) fn mini_timer(&self) -> &RefCell<Option<Subscription>> {
        &self.mini_timer
    }

    /// Writes the selected text, or what is typed next, in a font.
    pub fn set_font(&self, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        let font = || Some(FontRef::Name(name.into()));
        self.canvas().format_text(&RunProps {
            font_ascii: font(),
            font_high_ansi: font(),
            font_complex: font(),
            ..RunProps::default()
        });
    }

    /// Writes the selected text, or what is typed next, in a size in points.
    pub fn set_font_size(&self, points: f64) {
        // Word knows sizes in steps of half a point.
        let half = (points * 2.0).round().clamp(2.0, 3_276.0) as i32;
        let mut props = RunProps::default();
        props.set_size(half);
        self.canvas().format_text(&props);
    }

    /// The scrolling area of the view that the user works in.
    pub fn scroll_viewer(&self) -> Option<Ref<ScrollViewer>> {
        match self.lower_canvas() {
            Some(_) => self.split_parts(|parts| parts.viewer().cloned()),
            None => self.first_viewer(),
        }
    }

    pub(crate) fn first_viewer(&self) -> Option<Ref<ScrollViewer>> {
        self.parts.borrow().scroll_viewer.clone()
    }

    pub(crate) fn open_panes(&self) -> Vec<Rc<Pane>> {
        self.panes.borrow().iter().flatten().cloned().collect()
    }

    /// The ruler above the pages, whose kind of tab stop can be chosen.
    pub fn ruler(&self) -> Option<Ref<WordRuler>> {
        self.parts.borrow().horizontal.clone()
    }

    /// Zooms so that a point of a view stays where it is. In the other view that is the middle.
    pub(crate) fn zoom_in_view(&self, view: &Ref<WordCanvas>, factor: f64, point: Point) {
        let places = self.viewers().filter_map(|(canvas, viewer)| {
            let (offset, seen) = (viewer.offset(), viewer.viewport());
            let is_own = std::ptr::eq::<WordCanvas>(&**canvas, &**view);
            let middle = || Point::new(offset.x + seen.width / 2.0, offset.y + seen.height / 2.0);
            let point = if is_own { point } else { middle() };
            let page = canvas.page_at(point)?;
            Some((
                canvas,
                viewer,
                offset,
                point,
                page,
                canvas.to_page(page, point),
            ))
        });
        let places: Vec<_> = places.collect();
        self.is_zooming.set(true);
        self.set_zoom_factor(self.zoom_factor() * factor);
        self.is_zooming.set(false);
        // The size of the content has to be known for the new offset.
        self.update_layout();
        for (canvas, viewer, offset, point, page, on_page) in places {
            let moved = canvas.to_canvas(page, on_page);
            let new = Vector::new(offset.x + moved.x - point.x, offset.y + moved.y - point.y);
            let (extent, view) = (viewer.extent(), viewer.viewport());
            let limited =
                |value: f64, extent: f64, view: f64| value.clamp(0.0, (extent - view).max(0.0));
            viewer.set_offset(Vector::new(
                limited(new.x, extent.width, view.width),
                limited(new.y, extent.height, view.height),
            ));
        }
    }

    /// Zooms around the middle of what is seen.
    pub fn zoom_by(&self, factor: f64) {
        let middle = self.scroll_viewer().map_or(Point::default(), |viewer| {
            let (offset, view) = (viewer.offset(), viewer.viewport());
            Point::new(offset.x + view.width / 2.0, offset.y + view.height / 2.0)
        });
        self.zoom_in_view(&self.canvas().clone(), factor, middle);
    }

    /// Another view begins, and may need another zoom and other parts of the control.
    fn update_view(&self) {
        let view = self.canvas.view();
        let old = self.view.replace(view);
        let is_reading = view == WordView::Read;
        if is_reading {
            self.set_is_split(false);
        }
        if view == old {
            return;
        }
        if is_reading {
            self.zoom_before.set((self.mode.get(), self.zoom_factor()));
            self.mode.set(ZoomMode::Fixed);
            if let Some(zoom) = self.canvas.reading_zoom() {
                self.set_zoom_factor(zoom);
            }
        } else if old == WordView::Read {
            let (mode, zoom) = self.zoom_before.get();
            self.set_zoom_factor(zoom);
            self.set_zoom_mode(mode);
        }
        let parts = self.parts.borrow();
        for button in parts.turns.iter().flatten() {
            button.set_is_visible(is_reading);
        }
    }

    fn fit(&self) {
        let mode = self.mode.get();
        let is_paper = self.canvas.view() == WordView::Print;
        if mode == ZoomMode::Fixed || self.is_fitting.get() || !is_paper {
            return;
        }
        let Some((viewer, session)) = self.scroll_viewer().zip(self.session()) else {
            return;
        };
        let page = self.canvas().focus_page();
        let (size, margins) =
            session.layout(|layout, _| (layout.page_size(page), layout.page_margins(page)));
        let text = margins.map_or(size.0, |margins| margins.width + 24.0);
        let Some(zoom) = fitting(viewer.viewport(), size, text, mode) else {
            return;
        };
        self.is_fitting.set(true);
        self.set_zoom_factor(zoom);
        self.is_fitting.set(false);
    }

    /// From the canvas to the part of the control that is seen.
    pub(crate) fn to_viewport(&self, point: Point) -> Point {
        let Some(viewer) = self.scroll_viewer() else {
            return point;
        };
        // The second view is below the first one.
        let (offset, top) = (viewer.offset(), viewer.bounds().y);
        Point::new(point.x - offset.x, top + point.y - offset.y)
    }

    pub(crate) fn invalidate_rulers(&self) {
        let parts = self.parts.borrow();
        let rulers = parts.horizontal.iter().chain(&parts.vertical);
        for ruler in rulers.filter(|ruler| ruler.is_visible()) {
            ruler.invalidate_visual();
        }
    }

    fn update_rulers(&self) {
        let options = self.session().map(|session| session.view_options());
        let is_shown = |ruler: Orientation| {
            options.is_some_and(|options| {
                let has_ruler = match options.view {
                    WordView::Print => true,
                    // Only paper has a height.
                    WordView::Web | WordView::Draft => ruler == Orientation::Horizontal,
                    WordView::Read | WordView::Outline => false,
                };
                options.shows_rulers && has_ruler
            })
        };
        let parts = self.parts.borrow();
        if let Some(ruler) = &parts.horizontal {
            ruler.set_is_visible(is_shown(Orientation::Horizontal));
        }
        if let Some(ruler) = &parts.vertical {
            ruler.set_is_visible(is_shown(Orientation::Vertical));
        }
    }
}

/// The zoom that shows pages of a size in a viewport.
fn fitting(view: Size, page: (f64, f64), text: f64, mode: ZoomMode) -> Option<f64> {
    let (width, height) = (view.width - 2.0 * MARGIN, view.height - 2.0 * MARGIN);
    if width < 16.0 || height < 16.0 || page.0 <= 0.0 || page.1 <= 0.0 {
        return None;
    }
    // A little less than all, or a scroll bar would take some of it.
    let zoom = match mode {
        ZoomMode::Fixed => return None,
        ZoomMode::PageWidth => width / page.0,
        ZoomMode::TextWidth => view.width / text,
        ZoomMode::WholePage => (width / page.0).min(height / page.1),
    } * 0.9999;
    Some(zoom.clamp(MIN_ZOOM_FACTOR, MAX_ZOOM_FACTOR))
}
