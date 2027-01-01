//! The control: a scrolling, zooming view of the pages of a PDF document.
//!
//! WinUI and WPF have no PDF control, and the PDF API of the Windows platform
//! (`Windows.Data.Pdf`) renders pages to bitmaps; the name `PdfView` is FerroUI's, recorded in
//! docs/pdf.md. The document types keep the names of `Windows.Data.Pdf` (`PdfDocument`, `PdfPage`).

use crate::automation::PdfViewAutomationPeer;
use crate::document::{PdfDocument, PdfError};
use crate::links::{PdfLink, PdfLinkTarget};
use crate::outline::{PdfBookmark, PdfMetadata};
use crate::page_cache::DEFAULT_PAGE_CACHE_BUDGET;
use crate::presenter::{PdfPagesPresenter, DIPS_PER_POINT};
use crate::text::{PdfSearchMatch, PdfSearchOptions, PdfTextSelection};
use ferroui_base::input::platform::ClipboardExtensions;
use ferroui_base::input::{
    InputElementImpl, InputElementImplExt, Key, KeyEventArgs, KeyModifiers, PointerPressedEventArgs,
    PointerWheelEventArgs,
};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::IBrush;
use ferroui_base::platform::{AssetLoader, ResourceDestination, WebResourceLoader, WebResourceRequest};
use ferroui_base::reactive::{Disposable, IDisposable, Subscription};
use ferroui_base::threading::{CancellationToken, Dispatcher};
use ferroui_base::utilities::{HandlerList, UriRef};
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_properties, instantiate, FerroObjectImpl, FerroObjectImplExt, FerroProperty,
    FerroPropertyChangedEventArgs, Ref, Size, StyledElementImpl, StyledProperty, Vector, VisualImpl, VisualImplExt,
    VisualTreeAttachmentEventArgs,
};
use ferroui_controls::automation::peers::AutomationPeer;
use ferroui_controls::primitives::{
    TemplateAppliedEventArgs, TemplatedControl, TemplatedControlImpl, TemplatedControlImplExt,
};
use ferroui_controls::{ControlImpl, ScrollViewer, TopLevel};
use std::cell::{Cell, RefCell};
use std::io::Read;
use std::rc::Rc;

/// The smallest and the largest zoom factor.
pub const MIN_ZOOM_FACTOR: f64 = 0.1;
pub const MAX_ZOOM_FACTOR: f64 = 10.0;
/// What one notch of the wheel with Control held multiplies the zoom by.
const WHEEL_ZOOM_STEP: f64 = 1.1;
/// What keyboard zoom in / out multiplies or divides the zoom by.
const KEYBOARD_ZOOM_STEP: f64 = 1.15;

/// What a click on a link reports. Setting `handled` keeps the view from following a link to a
/// page of the document; the view never opens an address by itself.
pub struct PdfLinkClickedEventArgs {
    /// The link.
    pub link: PdfLink,
    handled: Cell<bool>,
}

impl PdfLinkClickedEventArgs {
    /// Whether a handler handled the click.
    pub fn handled(&self) -> bool {
        self.handled.get()
    }

    pub fn set_handled(&self, value: bool) {
        self.handled.set(value);
    }
}

/// The handlers of `link_clicked`.
type LinkClickedHandlers = HandlerList<dyn Fn(&PdfLinkClickedEventArgs)>;

#[derive(Default)]
struct Parts {
    scroll_viewer: Option<Ref<ScrollViewer>>,
    presenter: Option<Ref<PdfPagesPresenter>>,
}

/// Shows the pages of a PDF document in a scrolling column, zoomed by `ZoomFactor`.
///
/// PDFium parses the document; the page objects are drawn through the FerroUI drawing context,
/// so the render backend of the application draws them on its GPU. Only the pages near the
/// viewport have visuals, and each page's drawing commands are built once and kept for the
/// recently shown pages. A page with many drawing commands is drawn once into GPU textures of the
/// render backend and scrolled and zoomed as textures (`IsPageCacheEnabled`, within
/// [`page_cache_budget`](Self::page_cache_budget) bytes). A click on a link raises
/// [`link_clicked`](Self::link_clicked); a link to a page of the document then scrolls to it
/// unless a handler handled the click.
#[repr(C)]
pub struct PdfView {
    base: TemplatedControl,
    document: RefCell<Option<Rc<PdfDocument>>>,
    error: RefCell<Option<PdfError>>,
    page_cache_budget: Cell<u64>,
    parts: RefCell<Parts>,
    link_handlers: Rc<LinkClickedHandlers>,
    search_matches: RefCell<Vec<PdfSearchMatch>>,
    active_search_match: Cell<Option<usize>>,
    text_selection: Cell<Option<PdfTextSelection>>,
    active_load_token: RefCell<Option<CancellationToken>>,
    load_generation: Cell<u64>,
}

impl Drop for PdfView {
    fn drop(&mut self) {
        if let Some(token) = self.active_load_token.borrow_mut().take() {
            token.cancel();
        }
        *self.document.borrow_mut() = None;
    }
}

ferro_class!(PdfView: TemplatedControl);
ferroui_base::ferro_class_info!(PdfView {
    new: PdfView::new,
    markup: {
        namespace: "FerroUI.Controls",
        attributes: [
            TemplatePart("PART_ScrollViewer", type(Ref<ScrollViewer>)),
            TemplatePart("PART_PagesPresenter", type(Ref<PdfPagesPresenter>)),
        ],
    },
});
ferro_impl_classes!(PdfView: StyledElementImpl, LayoutableImpl, InteractiveImpl);

#[ferroui_base::ferro_override]
impl ControlImpl for PdfView {
    fn on_create_automation_peer(this: &Self) -> Ref<AutomationPeer> {
        PdfViewAutomationPeer::new(this).upcast()
    }
}

#[ferroui_base::ferro_override]
impl VisualImpl for PdfView {
    fn on_detached_from_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        this.cancel_pending_load();
        Self::parent_on_detached_from_visual_tree(this, e);
    }
}

#[ferroui_base::ferro_override]
impl FerroObjectImpl for PdfView {
    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);
        let property = change.property();
        if property == Self::source_property().as_property() {
            this.load_source();
        } else if property == Self::zoom_factor_property().as_property() {
            if let Some(presenter) = this.presenter() {
                presenter.set_zoom(this.zoom_factor());
            }
        } else if property == Self::page_spacing_property().as_property() {
            if let Some(presenter) = this.presenter() {
                presenter.set_spacing(this.page_spacing());
            }
        } else if property == Self::is_page_cache_enabled_property().as_property() {
            if let Some(presenter) = this.presenter() {
                presenter.set_page_cache_enabled(this.is_page_cache_enabled());
            }
        } else if property == Self::page_background_property().as_property()
            || property == Self::page_border_brush_property().as_property()
        {
            if let Some(presenter) = this.presenter() {
                presenter.set_page_brushes(this.page_background(), this.page_border_brush());
            }
        }
    }
}

#[ferroui_base::ferro_override]
impl TemplatedControlImpl for PdfView {
    fn on_apply_template(this: &Self, e: &TemplateAppliedEventArgs) {
        Self::parent_on_apply_template(this, e);
        if let Some(old) = this.presenter() {
            old.set_link_handler(None);
            old.set_selection_handler(None);
            old.set_document(None);
        }
        let parts = Parts {
            scroll_viewer: e.name_scope().find_as::<ScrollViewer>("PART_ScrollViewer"),
            presenter: e.name_scope().find_as::<PdfPagesPresenter>("PART_PagesPresenter"),
        };
        if let Some(presenter) = &parts.presenter {
            presenter.set_zoom(this.zoom_factor());
            presenter.set_spacing(this.page_spacing());
            presenter.set_page_brushes(this.page_background(), this.page_border_brush());
            presenter.set_page_cache_enabled(this.is_page_cache_enabled());
            presenter.set_page_cache_budget(this.page_cache_budget());
            presenter.set_document(this.document());
            presenter.set_search_highlights(this.search_matches.borrow().clone(), this.active_search_match.get());
            presenter.set_selection(this.text_selection.get());
            let weak = this.to_ref().downgrade();
            presenter.set_link_handler(Some(Rc::new(move |link: &PdfLink| {
                if let Some(this) = weak.upgrade() {
                    this.on_link_clicked(link);
                }
            })));
            let weak = this.to_ref().downgrade();
            presenter.set_selection_handler(Some(Rc::new(move |selection| {
                if let Some(this) = weak.upgrade() {
                    this.text_selection.set(selection);
                }
            })));
        }
        *this.parts.borrow_mut() = parts;
    }
}

#[ferroui_base::ferro_override]
impl InputElementImpl for PdfView {
    fn on_pointer_pressed(this: &Self, e: &PointerPressedEventArgs) {
        Self::parent_on_pointer_pressed(this, e);
        if this.focusable() {
            let _ = this.focus();
        }
    }

    fn on_pointer_wheel_changed(this: &Self, e: &PointerWheelEventArgs) {
        let zoom_modifier = e.key_modifiers().intersects(KeyModifiers::CONTROL | KeyModifiers::META);
        if zoom_modifier && e.delta().y != 0.0 {
            let factor = WHEEL_ZOOM_STEP.powf(e.delta().y);
            this.set_zoom_factor(this.zoom_factor() * factor);
            e.set_handled(true);
            return;
        }
        Self::parent_on_pointer_wheel_changed(this, e);
    }

    fn on_key_down(this: &Self, e: &KeyEventArgs) {
        Self::parent_on_key_down(this, e);
        if e.handled() {
            return;
        }
        let modifiers = e.key_modifiers;
        let command = modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::META);
        match e.key {
            Key::C if command => {
                if this.copy_selected_text() {
                    e.set_handled(true);
                }
            }
            Key::OemPlus | Key::Add if command => {
                this.set_zoom_factor(this.zoom_factor() * KEYBOARD_ZOOM_STEP);
                e.set_handled(true);
            }
            Key::OemMinus | Key::Subtract if command => {
                this.set_zoom_factor(this.zoom_factor() / KEYBOARD_ZOOM_STEP);
                e.set_handled(true);
            }
            Key::D0 | Key::NumPad0 if command => {
                this.set_zoom_factor(1.0);
                e.set_handled(true);
            }
            Key::Home => {
                if this.page_count() > 0 {
                    this.scroll_to_page(0, None);
                    e.set_handled(true);
                }
            }
            Key::End => {
                let count = this.page_count();
                if count > 0 {
                    this.scroll_to_page(count - 1, None);
                    e.set_handled(true);
                }
            }
            Key::Escape => {
                if this.text_selection.get().is_some() {
                    this.clear_selection();
                    e.set_handled(true);
                } else if !this.search_matches.borrow().is_empty() {
                    this.clear_search();
                    e.set_handled(true);
                }
            }
            _ => {}
        }
    }
}

ferro_properties! {
    impl PdfView {
        /// Defines the `Source` property: the address of the document, a `ferres://` asset of the
        /// application or a path of the file system. Setting it opens the document.
        pub fn source_property() -> StyledProperty<Option<String>> {
            FerroProperty::register::<PdfView, _>("Source", None)
        }
        /// Defines the `ZoomFactor` property: 1 shows a page at its size (a point is 1/72 inch),
        /// from 0.1 to 10.
        pub fn zoom_factor_property() -> StyledProperty<f64> {
            FerroProperty::register::<PdfView, _>("ZoomFactor", 1.0)
        }
        /// Defines the `PageSpacing` property: the space around and between the pages.
        pub fn page_spacing_property() -> StyledProperty<f64> {
            FerroProperty::register::<PdfView, _>("PageSpacing", 12.0)
        }
        /// Defines the `PageBackground` property: the paper under a page's content; white when
        /// not set.
        pub fn page_background_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
            FerroProperty::register::<PdfView, _>("PageBackground", None)
        }
        /// Defines the `PageBorderBrush` property: a one pixel border around each page.
        pub fn page_border_brush_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
            FerroProperty::register::<PdfView, _>("PageBorderBrush", None)
        }
        /// Defines the `IsPageCacheEnabled` property: whether a page with many drawing commands is
        /// drawn once into GPU textures and scrolled and zoomed as textures (the default), or
        /// every page is drawn from its commands.
        pub fn is_page_cache_enabled_property() -> StyledProperty<bool> {
            FerroProperty::register::<PdfView, _>("IsPageCacheEnabled", true)
        }
    }
}

impl PdfView {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: TemplatedControl::construct(),
            document: RefCell::new(None),
            error: RefCell::new(None),
            page_cache_budget: Cell::new(DEFAULT_PAGE_CACHE_BUDGET),
            parts: RefCell::new(Parts::default()),
            link_handlers: Rc::new(HandlerList::new()),
            search_matches: RefCell::new(Vec::new()),
            active_search_match: Cell::new(None),
            text_selection: Cell::new(None),
            active_load_token: RefCell::new(None),
            load_generation: Cell::new(0),
        }
    }

    fn cancel_pending_load(&self) {
        self.load_generation.set(self.load_generation.get().wrapping_add(1));
        if let Some(token) = self.active_load_token.borrow_mut().take() {
            token.cancel();
        }
    }

    /// Creates a view without a document.
    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.set_focusable(true);
        this
    }

    pub fn source(&self) -> Option<String> {
        self.get_value(Self::source_property())
    }

    pub fn set_source(&self, value: Option<&str>) {
        self.set_value(Self::source_property(), value.map(str::to_owned));
    }

    pub fn zoom_factor(&self) -> f64 {
        self.get_value(Self::zoom_factor_property()).clamp(MIN_ZOOM_FACTOR, MAX_ZOOM_FACTOR)
    }

    pub fn set_zoom_factor(&self, value: f64) {
        let value = if value.is_finite() { value.clamp(MIN_ZOOM_FACTOR, MAX_ZOOM_FACTOR) } else { 1.0 };
        self.set_value(Self::zoom_factor_property(), value);
    }

    pub fn page_spacing(&self) -> f64 {
        self.get_value(Self::page_spacing_property())
    }

    pub fn set_page_spacing(&self, value: f64) {
        self.set_value(Self::page_spacing_property(), value);
    }

    pub fn page_background(&self) -> Option<Rc<dyn IBrush>> {
        self.get_value(Self::page_background_property())
    }

    pub fn set_page_background(&self, value: Option<Rc<dyn IBrush>>) {
        self.set_value(Self::page_background_property(), value);
    }

    pub fn page_border_brush(&self) -> Option<Rc<dyn IBrush>> {
        self.get_value(Self::page_border_brush_property())
    }

    pub fn set_page_border_brush(&self, value: Option<Rc<dyn IBrush>>) {
        self.set_value(Self::page_border_brush_property(), value);
    }

    pub fn is_page_cache_enabled(&self) -> bool {
        self.get_value(Self::is_page_cache_enabled_property())
    }

    pub fn set_is_page_cache_enabled(&self, value: bool) {
        self.set_value(Self::is_page_cache_enabled_property(), value);
    }

    /// The bytes the GPU textures of the pages may take: [`DEFAULT_PAGE_CACHE_BUDGET`] (the byte
    /// limit of the media frames) unless set. A page whose textures do not fit is drawn from its
    /// commands.
    pub fn page_cache_budget(&self) -> u64 {
        self.page_cache_budget.get()
    }

    pub fn set_page_cache_budget(&self, bytes: u64) {
        self.page_cache_budget.set(bytes);
        if let Some(presenter) = self.presenter() {
            presenter.set_page_cache_budget(bytes);
        }
    }

    /// The document shown.
    pub fn document(&self) -> Option<Rc<PdfDocument>> {
        self.document.borrow().clone()
    }

    /// Shows a document, or none.
    pub fn set_document(&self, document: Option<Rc<PdfDocument>>) {
        *self.document.borrow_mut() = document.clone();
        *self.error.borrow_mut() = None;
        self.search_matches.borrow_mut().clear();
        self.active_search_match.set(None);
        self.text_selection.set(None);
        if let Some(presenter) = self.presenter() {
            presenter.set_document(document);
        }
        if let Some(scroll_viewer) = self.scroll_viewer() {
            scroll_viewer.set_offset(Vector::new(0.0, 0.0));
        }
    }

    /// Opens a document from its bytes and shows it.
    pub fn load_from_bytes(&self, data: impl Into<Box<[u8]>>, password: Option<&str>) -> Result<(), PdfError> {
        match PdfDocument::load_from_bytes(data, password) {
            Ok(document) => {
                self.set_document(Some(document));
                Ok(())
            }
            Err(error) => {
                self.set_document(None);
                *self.error.borrow_mut() = Some(error.clone());
                Err(error)
            }
        }
    }

    /// Why the last document could not be opened (from `Source` or [`load_from_bytes`](Self::load_from_bytes)).
    pub fn error(&self) -> Option<PdfError> {
        self.error.borrow().clone()
    }

    /// The number of pages of the document.
    pub fn page_count(&self) -> usize {
        self.document().map_or(0, |document| document.page_count())
    }

    /// The index of the page at the top of the viewport.
    pub fn current_page_index(&self) -> Option<usize> {
        let presenter = self.presenter()?;
        let offset = self.scroll_viewer().map_or(0.0, |scroll_viewer| scroll_viewer.offset().y);
        presenter.page_at(offset)
    }

    /// Scrolls so that the page is at the top of the viewport; `point` (in points from the
    /// page's top left corner) is brought to the top instead when given.
    pub fn scroll_to_page(&self, index: usize, point: Option<ferroui_base::Point>) {
        let (Some(presenter), Some(scroll_viewer)) = (self.presenter(), self.scroll_viewer()) else { return };
        let Some(bounds) = presenter.page_bounds(index) else { return };
        let zoom = self.zoom_factor() * DIPS_PER_POINT;
        let y = match point {
            Some(point) => bounds.y + point.y * zoom,
            None => bounds.y - self.page_spacing(),
        };
        let x = scroll_viewer.offset().x;
        scroll_viewer.set_offset(Vector::new(x, y.max(0.0)));
    }

    /// The vertical scroll offset of the pages.
    pub fn vertical_offset(&self) -> f64 {
        self.scroll_viewer().map_or(0.0, |scroll_viewer| scroll_viewer.offset().y)
    }

    /// Scrolls the pages to a vertical offset (WPF `ScrollViewer.ScrollToVerticalOffset`).
    pub fn scroll_to_vertical_offset(&self, offset: f64) {
        if let Some(scroll_viewer) = self.scroll_viewer() {
            let x = scroll_viewer.offset().x;
            scroll_viewer.set_offset(Vector::new(x, offset.max(0.0)));
        }
    }

    /// The document's outline (table of contents / bookmarks), or empty when no document is loaded.
    pub fn bookmarks(&self) -> Vec<PdfBookmark> {
        self.document().map(|document| document.bookmarks()).unwrap_or_default()
    }

    /// Standard `/Info` metadata of the loaded document, if any.
    pub fn metadata(&self) -> Option<PdfMetadata> {
        self.document().map(|document| document.metadata())
    }

    /// Searches the loaded document for `query`, highlights all matches, scrolls to the first
    /// match if found, and returns the total number of matches.
    pub fn search(&self, query: &str, options: PdfSearchOptions) -> usize {
        let matches = self.document().map(|document| document.search(query, options)).unwrap_or_default();
        let count = matches.len();
        let active = (count > 0).then_some(0);
        *self.search_matches.borrow_mut() = matches.clone();
        self.active_search_match.set(active);
        if let Some(presenter) = self.presenter() {
            presenter.set_search_highlights(matches, active);
        }
        if let Some(index) = active {
            self.scroll_to_search_match(index);
        }
        count
    }

    /// All matches from the most recent [`search`](Self::search).
    pub fn search_matches(&self) -> Vec<PdfSearchMatch> {
        self.search_matches.borrow().clone()
    }

    /// Zero-based index of the currently highlighted active search match, if any.
    pub fn active_search_match_index(&self) -> Option<usize> {
        self.active_search_match.get()
    }

    /// Advances to the next search match (wrapping to 0 after the last), scrolls to it, and
    /// returns the new active match index.
    pub fn next_search_match(&self) -> Option<usize> {
        let count = self.search_matches.borrow().len();
        if count == 0 {
            return None;
        }
        let next = self.active_search_match.get().map_or(0, |index| (index + 1) % count);
        self.set_active_search_match(next);
        Some(next)
    }

    /// Moves to the previous search match (wrapping to the last before 0), scrolls to it, and
    /// returns the new active match index.
    pub fn previous_search_match(&self) -> Option<usize> {
        let count = self.search_matches.borrow().len();
        if count == 0 {
            return None;
        }
        let prev = self.active_search_match.get().map_or(count - 1, |index| if index == 0 { count - 1 } else { index - 1 });
        self.set_active_search_match(prev);
        Some(prev)
    }

    /// Clears all search matches and removes their highlight overlays.
    pub fn clear_search(&self) {
        self.search_matches.borrow_mut().clear();
        self.active_search_match.set(None);
        if let Some(presenter) = self.presenter() {
            presenter.set_search_highlights(Vec::new(), None);
        }
    }

    /// The active character selection on a page, if any.
    pub fn text_selection(&self) -> Option<PdfTextSelection> {
        self.text_selection.get().filter(|sel| !sel.is_empty())
    }

    /// Extracts the currently selected text, or `None` when nothing is selected.
    pub fn selected_text(&self) -> Option<String> {
        let selection = self.text_selection()?;
        let document = self.document()?;
        let page = document.get_page(selection.page_index)?;
        let text = page.extract_text_range(selection.start_char, selection.len());
        (!text.is_empty()).then_some(text)
    }

    /// Programmatically selects characters `[start_char, end_char)` on `page_index`.
    pub fn select_text(&self, page_index: usize, start_char: usize, end_char: usize) {
        let selection = (page_index < self.page_count())
            .then(|| PdfTextSelection::normalized(page_index, start_char, end_char))
            .filter(|sel| !sel.is_empty());
        self.text_selection.set(selection);
        if let Some(presenter) = self.presenter() {
            presenter.set_selection(selection);
        }
    }

    /// Clears the current text selection.
    pub fn clear_selection(&self) {
        self.text_selection.set(None);
        if let Some(presenter) = self.presenter() {
            presenter.set_selection(None);
        }
    }

    /// Copies the currently selected text to the top-level clipboard. Returns `true` when non-empty
    /// text was dispatched to the clipboard.
    pub fn copy_selected_text(&self) -> bool {
        let Some(text) = self.selected_text() else { return false };
        let Some(clipboard) = TopLevel::get_top_level(Some(self)).and_then(|tl| tl.clipboard()) else {
            return false;
        };
        drop(Dispatcher::ui_thread().spawn_local(async move {
            let _ = clipboard.set_text_async(Some(&text)).await;
        }));
        true
    }

    /// Adjusts [`zoom_factor`](Self::zoom_factor) so the current (or first) page fits the viewport
    /// width, keeping [`page_spacing`](Self::page_spacing) margins.
    pub fn fit_width(&self) {
        if let Some(zoom) = self.compute_fit_zoom(false) {
            self.set_zoom_factor(zoom);
        }
    }

    /// Adjusts [`zoom_factor`](Self::zoom_factor) so the entire current (or first) page fits
    /// within the viewport width and height.
    pub fn fit_page(&self) {
        if let Some(zoom) = self.compute_fit_zoom(true) {
            self.set_zoom_factor(zoom);
        }
    }

    fn compute_fit_zoom(&self, fit_height: bool) -> Option<f64> {
        let document = self.document()?;
        let page_index = self.current_page_index().unwrap_or(0);
        let page_points = document.page_size(page_index)?;
        let viewport = self
            .scroll_viewer()
            .map(|sv| sv.viewport())
            .filter(|size| size.width > 0.0 && size.height > 0.0)
            .unwrap_or_else(|| self.bounds().size());
        fit_zoom_for(viewport, page_points, self.page_spacing(), fit_height)
    }

    fn set_active_search_match(&self, index: usize) {
        self.active_search_match.set(Some(index));
        if let Some(presenter) = self.presenter() {
            presenter.set_search_highlights(self.search_matches.borrow().clone(), Some(index));
        }
        self.scroll_to_search_match(index);
    }

    fn scroll_to_search_match(&self, index: usize) {
        let target = self
            .search_matches
            .borrow()
            .get(index)
            .map(|item| (item.page_index, item.bounds.first().map(|rect| ferroui_base::Point::new(rect.x, rect.y))));
        if let Some((page_index, point)) = target {
            self.scroll_to_page(page_index, point);
        }
    }

    /// Occurs when a link of a page is clicked, before the view follows a link to a page.
    pub fn link_clicked(&self, handler: impl Fn(&PdfLinkClickedEventArgs) + 'static) -> Subscription {
        let handlers = self.link_handlers.clone();
        let token = handlers.add(Rc::new(handler));
        let disposable: Rc<dyn IDisposable> = Disposable::create(move || {
            handlers.remove(token);
        });
        Subscription::new(disposable)
    }

    fn presenter(&self) -> Option<Ref<PdfPagesPresenter>> {
        self.parts.borrow().presenter.clone()
    }

    fn scroll_viewer(&self) -> Option<Ref<ScrollViewer>> {
        self.parts.borrow().scroll_viewer.clone()
    }

    fn on_link_clicked(&self, link: &PdfLink) {
        let args = PdfLinkClickedEventArgs { link: link.clone(), handled: Cell::new(false) };
        for (_, handler) in self.link_handlers.snapshot().iter() {
            handler(&args);
        }
        if args.handled() {
            return;
        }
        if let PdfLinkTarget::Page { index, point } = &link.target {
            self.scroll_to_page(*index, *point);
        }
    }

    /// Opens the document `Source` names: a `ferres://` asset, a local path / `file://` URI, or
    /// asynchronously via [`WebResourceLoader`] for `data:`, `https:`, `http:`, and custom web
    /// resource schemes.
    fn load_source(&self) {
        self.cancel_pending_load();
        let Some(source) = self.source().filter(|source| !source.trim().is_empty()) else {
            self.set_document(None);
            return;
        };
        let trimmed = source.trim();
        if let Ok(req) = WebResourceRequest::parse(trimmed) {
            let scheme = req.scheme();
            let is_data = scheme.as_deref() == Some("data");
            let is_local_or_asset = matches!(
                scheme.as_deref(),
                None | Some("file") | Some("ferres") | Some("resm")
            );
            if !is_local_or_asset {
                let req = req.with_destination(ResourceDestination::Document);
                let loader = if is_data {
                    Some(WebResourceLoader::current())
                } else {
                    WebResourceLoader::try_current().filter(|l| l.can_load(&req))
                };
                if let Some(loader) = loader {
                    let generation = self.load_generation.get();
                    let token = CancellationToken::new();
                    *self.active_load_token.borrow_mut() = Some(token.clone());
                    let weak = self.to_ref().downgrade();
                    drop(Dispatcher::ui_thread().spawn_local(async move {
                        let fetched = loader.load(req, &token).await;
                        let Some(view) = weak.upgrade() else { return };
                        if view.load_generation.get() != generation || token.is_cancelled() {
                            return;
                        }
                        view.active_load_token.borrow_mut().take();
                        match fetched {
                            Ok(lease) => {
                                let data = lease.as_bytes().to_vec();
                                drop(lease);
                                if let Err(error) = view.load_from_bytes(data, None) {
                                    *view.error.borrow_mut() = Some(error);
                                }
                            }
                            Err(err) => {
                                *view.error.borrow_mut() = Some(PdfError::Io(err.to_string()));
                            }
                        }
                    }));
                    return;
                }
            }
        }
        let data = read_source(trimmed);
        let result = data.and_then(|data| self.load_from_bytes(data, None));
        if let Err(error) = result {
            *self.error.borrow_mut() = Some(error);
        }
    }
}

fn read_source(source: &str) -> Result<Vec<u8>, PdfError> {
    let is_asset = source.len() > 9 && source[..9].eq_ignore_ascii_case("ferres://");
    if is_asset {
        let uri = UriRef::parse(source).map_err(|error| PdfError::Io(error.to_string()))?;
        let mut stream = AssetLoader::open(&uri, None).map_err(|error| PdfError::Io(error.to_string()))?;
        let mut data = Vec::new();
        stream.read_to_end(&mut data).map_err(|error| PdfError::Io(error.to_string()))?;
        return Ok(data);
    }
    #[cfg(any(unix, windows, target_os = "redox", target_os = "wasi", target_os = "hermit"))]
    if let Ok(parsed) = UriRef::parse(source) {
        if let Some(url) = parsed.as_url().filter(|u| u.scheme().eq_ignore_ascii_case("file")) {
            let path = url.to_file_path().map_err(|_| PdfError::Io(format!("invalid file URI: {source}")))?;
            return std::fs::read(path).map_err(|error| PdfError::Io(error.to_string()));
        }
    }
    std::fs::read(source).map_err(|error| PdfError::Io(error.to_string()))
}

/// Computes the clamped fit-to-width (or fit-to-page) zoom factor for a page in points inside
/// `viewport` DIPs with `spacing` DIP margins.
pub(crate) fn fit_zoom_for(viewport: Size, page_points: Size, spacing: f64, fit_height: bool) -> Option<f64> {
    if !viewport.width.is_finite()
        || !viewport.height.is_finite()
        || !page_points.width.is_finite()
        || !page_points.height.is_finite()
        || page_points.width <= 0.0
        || page_points.height <= 0.0
    {
        return None;
    }
    let margin = spacing.max(0.0) * 2.0;
    let avail_w = viewport.width - margin;
    if avail_w <= 0.0 {
        return None;
    }
    let width_zoom = avail_w / (page_points.width * DIPS_PER_POINT);
    let zoom = if fit_height {
        let avail_h = viewport.height - margin;
        if avail_h <= 0.0 {
            return None;
        }
        width_zoom.min(avail_h / (page_points.height * DIPS_PER_POINT))
    } else {
        width_zoom
    };
    zoom.is_finite().then(|| zoom.clamp(MIN_ZOOM_FACTOR, MAX_ZOOM_FACTOR))
}
