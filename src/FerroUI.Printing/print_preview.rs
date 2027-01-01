//! `PrintPreview`: shows a document with a ticket, with zoom, page navigation, one or two pages
//! or a grid, and thumbnails (Windows Forms' `PrintPreviewControl`, WPF's `DocumentViewer`).

use crate::page_recording::draw_page;
use crate::print_document::PrintDocument;
use crate::print_document_source::{IPrintDocumentSource, PageCount, PrintPage};
use crate::print_ticket::PrintTicket;
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::{InteractiveImpl, RoutedEventHandlerToken};
use ferroui_base::layout::{LayoutableImpl, LayoutableImplExt};
use ferroui_base::media::immutable::{ImmutablePen, ImmutableSolidColorBrush};
use ferroui_base::media::{Colors, DrawingContext, IBrush, IPen};
use ferroui_base::reactive::Subscription;
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_properties, ferro_property, instantiate, DirectProperty, FerroObjectImpl,
    FerroObjectImplExt, FerroProperty, FerroPropertyChangedEventArgs, Matrix, Rect, Ref, Size, StyledElementImpl,
    StyledProperty, VisualImpl, WeakRef,
};
use ferroui_controls::primitives::{TemplateAppliedEventArgs, TemplatedControl, TemplatedControlImpl, TemplatedControlImplExt, UniformGrid};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{Button, Control, ControlImpl, Panel};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

/// How [`PrintPreview`] sizes its pages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum PrintPreviewZoomMode {
    /// The pages shown fit the view.
    #[default]
    FitPage = 0,
    /// The pages shown fill the width of the view.
    FitWidth = 1,
    /// The pages are shown at [`PrintPreview::zoom`] percent.
    Percent = 2,
}

/// How many pages [`PrintPreview`] shows at a time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum PrintPreviewLayout {
    /// One page.
    #[default]
    SinglePage = 0,
    /// Two pages side by side.
    TwoPages = 1,
    /// [`PrintPreview::grid_columns`] by [`PrintPreview::grid_rows`] pages.
    Grid = 2,
}

/// The template parts of a preview.
#[derive(Default)]
struct Parts {
    pages_panel: Option<Ref<Panel>>,
    thumbnails: Option<Ref<Panel>>,
    scroll_viewer: Option<Ref<Control>>,
    buttons: Vec<(Ref<Button>, RoutedEventHandlerToken)>,
}

/// The smallest and the largest zoom, in percent.
const ZOOM_RANGE: (f64, f64) = (10.0, 800.0);
/// The factor of one step of [`PrintPreview::zoom_in`] and [`PrintPreview::zoom_out`].
const ZOOM_STEP: f64 = 1.25;
/// The width of a thumbnail, in DIPs.
const THUMBNAIL_WIDTH: f64 = 120.0;

/// Shows a document as it prints with a ticket: one page, two pages or a grid, at a zoom that
/// fits the page, fits the width or is a percentage, with page navigation and thumbnails.
///
/// The document is a [`PrintDocument`] ([`document`](Self::document), usable in XAML) or any
/// [`IPrintDocumentSource`] ([`set_document_source`](Self::set_document_source)). It is paginated
/// again when the ticket changes ([`set_print_ticket`](Self::set_print_ticket)) or the document
/// invalidates its preview. The pages are the document's own visuals, drawn by the window's
/// renderer at screen resolution and kept once laid out; only the pages shown and the
/// thumbnails in view are laid out.
///
/// Template parts (all optional): `PART_PagesPanel` (a panel, a `UniformGrid` gets the columns
/// and rows of the layout), `PART_ScrollViewer` (the view the zoom fits), `PART_Thumbnails` (a
/// panel of thumbnails), and the buttons `PART_FirstPageButton`, `PART_PreviousPageButton`,
/// `PART_NextPageButton`, `PART_LastPageButton`, `PART_ZoomInButton`, `PART_ZoomOutButton`,
/// `PART_FitPageButton` and `PART_FitWidthButton`.
#[repr(C)]
pub struct PrintPreview {
    base: TemplatedControl,
    source: RefCell<Option<Rc<dyn IPrintDocumentSource>>>,
    ticket: RefCell<PrintTicket>,
    count: Cell<Option<PageCount>>,
    pages: RefCell<HashMap<usize, PrintPage>>,
    scale: Cell<f64>,
    parts: RefCell<Parts>,
    invalidated: RefCell<Option<Subscription>>,
    page_count: Cell<i32>,
    page_text: RefCell<String>,
    can_go_to_previous_page: Cell<bool>,
    can_go_to_next_page: Cell<bool>,
}

ferro_class!(PrintPreview: TemplatedControl);
ferroui_base::ferro_class_info!(PrintPreview { new: PrintPreview::new });
ferro_impl_classes!(PrintPreview: StyledElementImpl, VisualImpl, InteractiveImpl, InputElementImpl, ControlImpl);

impl PrintPreview {
    ferro_property!(for PrintPreview;
        /// Defines the read-only `PageCount` property.
        pub fn page_count_property() -> DirectProperty<PrintPreview, i32> {
            FerroProperty::register_direct::<PrintPreview, i32>("PageCount", |o| o.page_count(), None, 0)
        }
    );

    ferro_property!(for PrintPreview;
        /// Defines the read-only `PageText` property.
        pub fn page_text_property() -> DirectProperty<PrintPreview, String> {
            FerroProperty::register_direct::<PrintPreview, String>("PageText", |o| o.page_text(), None, String::new())
        }
    );

    ferro_property!(for PrintPreview;
        /// Defines the read-only `CanGoToPreviousPage` property.
        pub fn can_go_to_previous_page_property() -> DirectProperty<PrintPreview, bool> {
            FerroProperty::register_direct::<PrintPreview, bool>(
                "CanGoToPreviousPage",
                |o| o.can_go_to_previous_page(),
                None,
                false,
            )
        }
    );

    ferro_property!(for PrintPreview;
        /// Defines the read-only `CanGoToNextPage` property.
        pub fn can_go_to_next_page_property() -> DirectProperty<PrintPreview, bool> {
            FerroProperty::register_direct::<PrintPreview, bool>("CanGoToNextPage", |o| o.can_go_to_next_page(), None, false)
        }
    );
}

ferro_properties! { impl PrintPreview, also [
    PrintPreview::page_count_property,
    PrintPreview::page_text_property,
    PrintPreview::can_go_to_previous_page_property,
    PrintPreview::can_go_to_next_page_property,
] {
        /// Defines the `Document` property.
        pub fn document_property() -> StyledProperty<Option<Ref<PrintDocument>>> {
            FerroProperty::register::<PrintPreview, _>("Document", None)
        }

        /// Defines the `ZoomMode` property.
        pub fn zoom_mode_property() -> StyledProperty<PrintPreviewZoomMode> {
            FerroProperty::register::<PrintPreview, _>("ZoomMode", PrintPreviewZoomMode::FitPage)
        }

        /// Defines the `Zoom` property: the zoom of the `Percent` mode, in percent.
        pub fn zoom_property() -> StyledProperty<f64> {
            FerroProperty::register::<PrintPreview, _>("Zoom", 100.0)
        }

        /// Defines the `Layout` property.
        pub fn layout_property() -> StyledProperty<PrintPreviewLayout> {
            FerroProperty::register::<PrintPreview, _>("Layout", PrintPreviewLayout::SinglePage)
        }

        /// Defines the `GridColumns` property.
        pub fn grid_columns_property() -> StyledProperty<i32> {
            FerroProperty::register::<PrintPreview, _>("GridColumns", 3)
        }

        /// Defines the `GridRows` property.
        pub fn grid_rows_property() -> StyledProperty<i32> {
            FerroProperty::register::<PrintPreview, _>("GridRows", 2)
        }

        /// Defines the `CurrentPage` property: the first page shown, 1-based.
        pub fn current_page_property() -> StyledProperty<i32> {
            FerroProperty::register::<PrintPreview, _>("CurrentPage", 1)
        }

        /// Defines the `ShowThumbnails` property.
        pub fn show_thumbnails_property() -> StyledProperty<bool> {
            FerroProperty::register::<PrintPreview, _>("ShowThumbnails", true)
        }

        /// Defines the `PageSpacing` property: the space around the pages, in DIPs.
        pub fn page_spacing_property() -> StyledProperty<f64> {
            FerroProperty::register::<PrintPreview, _>("PageSpacing", 16.0)
        }

        /// Defines the `PageTextFormat` property: `{0}` is the current page, `{1}` the count.
        pub fn page_text_format_property() -> StyledProperty<String> {
            FerroProperty::register::<PrintPreview, _>("PageTextFormat", "Page {0} of {1}".to_owned())
        }
    }
}

#[ferroui_base::ferro_override]
impl FerroObjectImpl for PrintPreview {
    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);
        let property = change.property();
        if property == Self::document_property().as_property() {
            this.document_changed();
        } else if property == Self::layout_property().as_property()
            || property == Self::grid_columns_property().as_property()
            || property == Self::grid_rows_property().as_property()
            || property == Self::current_page_property().as_property()
        {
            this.update_views();
        } else if property == Self::zoom_mode_property().as_property()
            || property == Self::zoom_property().as_property()
            || property == Self::page_spacing_property().as_property()
        {
            this.invalidate_arrange();
        } else if property == Self::show_thumbnails_property().as_property() {
            this.update_thumbnails();
        } else if property == Self::page_text_format_property().as_property() {
            this.update_state();
        }
    }
}

#[ferroui_base::ferro_override]
impl LayoutableImpl for PrintPreview {
    fn arrange_override(this: &Self, final_size: Size) -> Size {
        let size = Self::parent_arrange_override(this, final_size);
        let viewport = this.parts.borrow().scroll_viewer.as_ref().map(|view| view.bounds().size()).unwrap_or(size);
        this.update_scale(viewport);
        size
    }
}

#[ferroui_base::ferro_override]
impl TemplatedControlImpl for PrintPreview {
    fn on_apply_template(this: &Self, e: &TemplateAppliedEventArgs) {
        Self::parent_on_apply_template(this, e);
        for (button, token) in std::mem::take(&mut this.parts.borrow_mut().buttons) {
            button.remove_handler(Button::click_event(), token);
        }
        let scope = e.name_scope();
        let mut buttons = Vec::new();
        let actions: [(&str, fn(&PrintPreview)); 8] = [
            ("PART_FirstPageButton", PrintPreview::first_page),
            ("PART_PreviousPageButton", PrintPreview::previous_page),
            ("PART_NextPageButton", PrintPreview::next_page),
            ("PART_LastPageButton", PrintPreview::last_page),
            ("PART_ZoomInButton", PrintPreview::zoom_in),
            ("PART_ZoomOutButton", PrintPreview::zoom_out),
            ("PART_FitPageButton", |preview| preview.set_zoom_mode(PrintPreviewZoomMode::FitPage)),
            ("PART_FitWidthButton", |preview| preview.set_zoom_mode(PrintPreviewZoomMode::FitWidth)),
        ];
        for (name, action) in actions {
            if let Some(button) = scope.find_as::<Button>(name) {
                let weak: WeakRef<PrintPreview> = this.to_ref().downgrade();
                let token = button.click(move |_, args| {
                    if let Some(preview) = weak.upgrade() {
                        args.set_handled(true);
                        action(&preview);
                    }
                });
                buttons.push((button, token));
            }
        }
        {
            let mut parts = this.parts.borrow_mut();
            parts.pages_panel = scope.find_as::<Panel>("PART_PagesPanel");
            parts.thumbnails = scope.find_as::<Panel>("PART_Thumbnails");
            parts.scroll_viewer = scope.find_as::<Control>("PART_ScrollViewer");
            parts.buttons = buttons;
        }
        this.update_views();
        this.update_thumbnails();
    }
}

impl PrintPreview {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: TemplatedControl::construct(),
            source: RefCell::new(None),
            ticket: RefCell::new(PrintTicket::default()),
            count: Cell::new(None),
            pages: RefCell::new(HashMap::new()),
            scale: Cell::new(0.0),
            parts: RefCell::new(Parts::default()),
            invalidated: RefCell::new(None),
            page_count: Cell::new(0),
            page_text: RefCell::new(String::new()),
            can_go_to_previous_page: Cell::new(false),
            can_go_to_next_page: Cell::new(false),
        }
    }

    /// A preview without a document.
    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// The document shown, as a [`PrintDocument`].
    pub fn document(&self) -> Option<Ref<PrintDocument>> {
        self.get_value(Self::document_property())
    }

    pub fn set_document(&self, value: Option<Ref<PrintDocument>>) {
        self.set_value(Self::document_property(), value);
    }

    /// The document shown.
    pub fn document_source(&self) -> Option<Rc<dyn IPrintDocumentSource>> {
        self.source.borrow().clone()
    }

    /// Shows any document; the [`document`](Self::document) property is left as it is.
    pub fn set_document_source(&self, source: Option<Rc<dyn IPrintDocumentSource>>) {
        *self.source.borrow_mut() = source;
        self.repaginate();
    }

    /// The ticket the document is shown with.
    pub fn print_ticket(&self) -> PrintTicket {
        self.ticket.borrow().clone()
    }

    /// Shows the document with another ticket: it is paginated again when the ticket differs.
    pub fn set_print_ticket(&self, ticket: PrintTicket) {
        if *self.ticket.borrow() == ticket {
            return;
        }
        *self.ticket.borrow_mut() = ticket;
        self.repaginate();
    }

    pub fn zoom_mode(&self) -> PrintPreviewZoomMode {
        self.get_value(Self::zoom_mode_property())
    }

    pub fn set_zoom_mode(&self, value: PrintPreviewZoomMode) {
        self.set_value(Self::zoom_mode_property(), value);
    }

    /// The zoom of the `Percent` mode, in percent.
    pub fn zoom(&self) -> f64 {
        self.get_value(Self::zoom_property())
    }

    pub fn set_zoom(&self, value: f64) {
        self.set_value(Self::zoom_property(), value.clamp(ZOOM_RANGE.0, ZOOM_RANGE.1));
    }

    pub fn layout(&self) -> PrintPreviewLayout {
        self.get_value(Self::layout_property())
    }

    pub fn set_layout(&self, value: PrintPreviewLayout) {
        self.set_value(Self::layout_property(), value);
    }

    pub fn grid_columns(&self) -> i32 {
        self.get_value(Self::grid_columns_property())
    }

    pub fn set_grid_columns(&self, value: i32) {
        self.set_value(Self::grid_columns_property(), value.max(1));
    }

    pub fn grid_rows(&self) -> i32 {
        self.get_value(Self::grid_rows_property())
    }

    pub fn set_grid_rows(&self, value: i32) {
        self.set_value(Self::grid_rows_property(), value.max(1));
    }

    /// The first page shown, 1-based.
    pub fn current_page(&self) -> i32 {
        self.get_value(Self::current_page_property())
    }

    pub fn set_current_page(&self, value: i32) {
        self.go_to_page(value);
    }

    pub fn show_thumbnails(&self) -> bool {
        self.get_value(Self::show_thumbnails_property())
    }

    pub fn set_show_thumbnails(&self, value: bool) {
        self.set_value(Self::show_thumbnails_property(), value);
    }

    pub fn page_spacing(&self) -> f64 {
        self.get_value(Self::page_spacing_property())
    }

    pub fn set_page_spacing(&self, value: f64) {
        self.set_value(Self::page_spacing_property(), value.max(0.0));
    }

    pub fn page_text_format(&self) -> String {
        self.get_value(Self::page_text_format_property())
    }

    pub fn set_page_text_format(&self, value: impl Into<String>) {
        self.set_value(Self::page_text_format_property(), value.into());
    }

    /// The number of pages known; more come when the count is intermediate.
    pub fn page_count(&self) -> i32 {
        self.page_count.get()
    }

    /// "Page 3 of 12", from [`page_text_format`](Self::page_text_format).
    pub fn page_text(&self) -> String {
        self.page_text.borrow().clone()
    }

    pub fn can_go_to_previous_page(&self) -> bool {
        self.can_go_to_previous_page.get()
    }

    pub fn can_go_to_next_page(&self) -> bool {
        self.can_go_to_next_page.get()
    }

    /// The scale the pages are shown at: DIPs on screen per DIP of the page.
    pub fn scale(&self) -> f64 {
        let scale = self.scale.get();
        if scale > 0.0 {
            scale
        } else {
            1.0
        }
    }

    /// The columns and rows of the pages shown.
    pub fn grid(&self) -> (usize, usize) {
        match self.layout() {
            PrintPreviewLayout::SinglePage => (1, 1),
            PrintPreviewLayout::TwoPages => (2, 1),
            PrintPreviewLayout::Grid => (self.grid_columns().max(1) as usize, self.grid_rows().max(1) as usize),
        }
    }

    /// The pages shown at a time.
    pub fn pages_per_view(&self) -> usize {
        let (columns, rows) = self.grid();
        columns * rows
    }

    /// The numbers of the pages shown, 1-based.
    pub fn visible_pages(&self) -> Vec<usize> {
        let count = self.page_count.get().max(0) as usize;
        let first = self.current_page().max(1) as usize;
        (first..first + self.pages_per_view()).filter(|&page| page <= count).collect()
    }

    /// Shows page `page` (1-based, clamped to the document): the view of the layout that holds
    /// it starts at it.
    pub fn go_to_page(&self, page: i32) {
        let count = self.page_count.get().max(1);
        self.set_value(Self::current_page_property(), page.clamp(1, count));
        self.update_state();
    }

    /// Shows the first page.
    pub fn first_page(&self) {
        self.go_to_page(1);
    }

    /// Shows the view before the current one.
    pub fn previous_page(&self) {
        self.go_to_page(self.current_page() - self.pages_per_view() as i32);
    }

    /// Shows the view after the current one.
    pub fn next_page(&self) {
        let next = self.current_page() + self.pages_per_view() as i32;
        if next <= self.page_count.get() {
            self.go_to_page(next);
        } else {
            self.extend_count(next as usize);
        }
    }

    /// Shows the last view.
    pub fn last_page(&self) {
        let count = self.page_count.get();
        let per_view = self.pages_per_view() as i32;
        self.go_to_page(((count - 1).max(0) / per_view) * per_view + 1);
    }

    /// Zooms in a step (switching to the `Percent` mode at the current scale).
    pub fn zoom_in(&self) {
        self.step_zoom(ZOOM_STEP);
    }

    /// Zooms out a step.
    pub fn zoom_out(&self) {
        self.step_zoom(1.0 / ZOOM_STEP);
    }

    fn step_zoom(&self, factor: f64) {
        let current = self.scale() * 100.0;
        self.set_zoom(current * factor);
        self.set_zoom_mode(PrintPreviewZoomMode::Percent);
    }

    /// The page `page_number` (1-based) of the document for the current ticket, laid out once
    /// and kept until the document is paginated again.
    pub fn get_page(&self, page_number: usize) -> Option<PrintPage> {
        if let Some(page) = self.pages.borrow().get(&page_number) {
            return Some(page.clone());
        }
        let source = self.source.borrow().clone()?;
        let ticket = self.print_ticket();
        let page = source.get_preview_page(page_number, &ticket)?;
        self.pages.borrow_mut().insert(page_number, page.clone());
        Some(page)
    }

    /// Renders page `page_number` (1-based) into an image at `dpi` (print to image) on the GPU the
    /// window of the preview renders with (or the device the platform registers), for an image
    /// export or a thumbnail kept elsewhere.
    ///
    /// # Errors
    ///
    /// [`PrintError::Document`](crate::PrintError::Document) past the end of the document; the
    /// errors of [`PageRasterizer::render_page_image`](crate::PageRasterizer::render_page_image).
    pub fn render_page_image(&self, page_number: usize, dpi: f64) -> Result<ferroui_base::media::imaging::Bitmap, crate::PrintError> {
        let page = self
            .get_page(page_number)
            .ok_or_else(|| crate::PrintError::Document(format!("the document has no page {page_number}")))?;
        let mut rasterizer = crate::PageRasterizer::new();
        let visual: &ferroui_base::Visual = self;
        if let Some(top_level) = ferroui_controls::TopLevel::get_top_level(Some(visual)) {
            rasterizer = rasterizer.for_top_level(&top_level);
        }
        rasterizer.render_page_image(&page, &self.print_ticket(), dpi)
    }

    /// Paginates the document again for the ticket and shows it from the current page.
    pub fn repaginate(&self) {
        self.pages.borrow_mut().clear();
        let source = self.source.borrow().clone();
        let count = source.map(|source| source.paginate(&self.print_ticket()));
        self.count.set(count);
        self.set_and_raise_cell(
            Self::page_count_property(),
            &self.page_count,
            count.map_or(0, |count| count.count().min(i32::MAX as usize) as i32),
        );
        self.go_to_page(self.current_page());
        self.update_views();
        self.update_thumbnails();
        self.invalidate_arrange();
    }

    /// An intermediate count grows as pages are asked for past it.
    fn extend_count(&self, page: usize) {
        if !matches!(self.count.get(), Some(PageCount::Intermediate(_))) {
            return;
        }
        if self.get_page(page).is_some() {
            let count = page.min(i32::MAX as usize) as i32;
            self.count.set(Some(PageCount::Intermediate(page)));
            self.set_and_raise_cell(Self::page_count_property(), &self.page_count, count);
            self.go_to_page(count);
            self.update_views();
            self.update_thumbnails();
        }
    }

    fn document_changed(&self) {
        let document = self.document();
        *self.invalidated.borrow_mut() = document.as_ref().map(|document| {
            let weak: WeakRef<PrintPreview> = self.to_ref().downgrade();
            document.preview_invalidated(move || {
                if let Some(preview) = weak.upgrade() {
                    preview.repaginate();
                }
            })
        });
        self.set_document_source(document.map(|document| document.document_source()));
    }

    fn update_state(&self) {
        let count = self.page_count.get();
        let current = self.current_page();
        let suffix = if matches!(self.count.get(), Some(PageCount::Intermediate(_))) { "+" } else { "" };
        let text = self
            .page_text_format()
            .replace("{0}", &current.min(count.max(0)).max(if count > 0 { 1 } else { 0 }).to_string())
            .replace("{1}", &format!("{count}{suffix}"));
        self.set_and_raise(Self::page_text_property(), &self.page_text, text);
        self.set_and_raise_cell(Self::can_go_to_previous_page_property(), &self.can_go_to_previous_page, current > 1);
        let more = current + (self.pages_per_view() as i32) <= count
            || matches!(self.count.get(), Some(PageCount::Intermediate(_)));
        self.set_and_raise_cell(Self::can_go_to_next_page_property(), &self.can_go_to_next_page, more);
    }

    /// Makes the views of the pages shown.
    fn update_views(&self) {
        self.update_state();
        let Some(panel) = self.parts.borrow().pages_panel.clone() else { return };
        let (columns, rows) = self.grid();
        if let Some(grid) = panel.cast::<UniformGrid>() {
            grid.set_columns(columns as i32);
            grid.set_rows(rows as i32);
        }
        let children = panel.children();
        children.clear();
        let weak: WeakRef<PrintPreview> = self.to_ref().downgrade();
        for page in self.visible_pages() {
            let view = PrintPreviewPage::for_preview(&weak, page, false);
            view.set_margin(ferroui_base::Thickness::uniform(self.page_spacing() / 2.0));
            children.add(view);
        }
    }

    /// Makes the thumbnails: a button with a small page for every page.
    fn update_thumbnails(&self) {
        let Some(panel) = self.parts.borrow().thumbnails.clone() else { return };
        let children = panel.children();
        children.clear();
        if !self.show_thumbnails() {
            return;
        }
        let weak: WeakRef<PrintPreview> = self.to_ref().downgrade();
        for page in 1..=self.page_count.get().max(0) as usize {
            let view = PrintPreviewPage::for_preview(&weak, page, true);
            let button = Button::new();
            button.set_content(Some(Control::boxed(&view)));
            AutomationProperties::set_name(&button, Some(&format!("Page {page}")));
            let weak = weak.clone();
            // The handler lives as long as the button, which the panel drops on the next update.
            let _token = button.click(move |_, _| {
                if let Some(preview) = weak.upgrade() {
                    preview.go_to_page(page as i32);
                }
            });
            children.add(button);
        }
    }

    /// The scale of the zoom mode for a view of `viewport`; the pages are measured again when it
    /// changes.
    fn update_scale(&self, viewport: Size) {
        let page = self.print_ticket().page_size();
        let (columns, rows) = self.grid();
        let spacing = self.page_spacing();
        let width = (viewport.width - spacing * (columns as f64 + 1.0)).max(1.0) / (page.width * columns as f64).max(1.0);
        let height = (viewport.height - spacing * (rows as f64 + 1.0)).max(1.0) / (page.height * rows as f64).max(1.0);
        let scale = match self.zoom_mode() {
            PrintPreviewZoomMode::FitPage => width.min(height),
            PrintPreviewZoomMode::FitWidth => width,
            PrintPreviewZoomMode::Percent => self.zoom() / 100.0,
        }
        .clamp(ZOOM_RANGE.0 / 100.0, ZOOM_RANGE.1 / 100.0);
        if (scale - self.scale.get()).abs() > 1e-4 {
            self.scale.set(scale);
            let panel = self.parts.borrow().pages_panel.clone();
            if let Some(panel) = panel {
                for child in panel.children().to_vec() {
                    child.invalidate_measure();
                }
            }
        }
    }
}

/// One page of a [`PrintPreview`]: the paper and the page drawn on it, at the scale of the
/// preview (or the width of a thumbnail). The page is laid out when the view is first measured.
#[repr(C)]
pub struct PrintPreviewPage {
    base: Control,
    owner: RefCell<Option<WeakRef<PrintPreview>>>,
    page_number: Cell<usize>,
    is_thumbnail: Cell<bool>,
    page: RefCell<Option<PrintPage>>,
}

ferro_class!(PrintPreviewPage: Control);
ferroui_base::ferro_class_info!(PrintPreviewPage { new: PrintPreviewPage::new });
ferro_impl_classes!(PrintPreviewPage: FerroObjectImpl, StyledElementImpl, InteractiveImpl, InputElementImpl, ControlImpl);

impl PrintPreviewPage {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            owner: RefCell::new(None),
            page_number: Cell::new(0),
            is_thumbnail: Cell::new(false),
            page: RefCell::new(None),
        }
    }

    /// A view that shows nothing until a preview owns it.
    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    fn for_preview(owner: &WeakRef<PrintPreview>, page_number: usize, is_thumbnail: bool) -> Ref<Self> {
        let view = Self::new();
        *view.owner.borrow_mut() = Some(owner.clone());
        view.page_number.set(page_number);
        view.is_thumbnail.set(is_thumbnail);
        view
    }

    /// The number of the page shown, 1-based.
    pub fn page_number(&self) -> usize {
        self.page_number.get()
    }

    /// Whether the view is a thumbnail.
    pub fn is_thumbnail(&self) -> bool {
        self.is_thumbnail.get()
    }

    fn owner(&self) -> Option<Ref<PrintPreview>> {
        self.owner.borrow().as_ref().and_then(WeakRef::upgrade)
    }

    /// The page, laid out by the document on first use.
    pub fn page(&self) -> Option<PrintPage> {
        if let Some(page) = self.page.borrow().clone() {
            return Some(page);
        }
        let page = self.owner()?.get_page(self.page_number.get())?;
        *self.page.borrow_mut() = Some(page.clone());
        Some(page)
    }
}

#[ferroui_base::ferro_override]
impl LayoutableImpl for PrintPreviewPage {
    fn measure_override(this: &Self, _available_size: Size) -> Size {
        let Some(owner) = this.owner() else { return Size::new(0.0, 0.0) };
        let size = this.page().map_or_else(|| owner.print_ticket().page_size(), |page| page.page_size);
        let scale = if this.is_thumbnail.get() { THUMBNAIL_WIDTH / size.width.max(1.0) } else { owner.scale() };
        Size::new(size.width * scale, size.height * scale)
    }
}

#[ferroui_base::ferro_override]
impl VisualImpl for PrintPreviewPage {
    fn render(this: &Self, context: &mut DrawingContext) {
        let bounds = Rect::from_size(this.bounds().size());
        let paper: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(Colors::WHITE));
        // A thin translucent edge, 0x60000000.
        let edge: Rc<dyn IPen> = Rc::new(ImmutablePen::from_uint32(0x6000_0000, 1.0));
        context.draw_rectangle(Some(&paper), Some(&edge), bounds, 0.0, 0.0, &Default::default());
        let (Some(page), Some(owner)) = (this.page(), this.owner()) else { return };
        if page.page_size.width <= 0.0 {
            return;
        }
        let scale = bounds.width / page.page_size.width;
        let clip = context.push_clip(bounds);
        let transform = context.push_transform(Matrix::create_scale(scale, scale));
        draw_page(context, &page, &owner.print_ticket());
        context.pop(transform);
        context.pop(clip);
    }
}
