//! The pages of a [`PdfView`](crate::PdfView): laid out in a column, realized only near the
//! viewport, each drawn by a visual of its own.
//!
//! Virtualization: the presenter knows every page's rectangle from the page sizes (no page is
//! loaded for that) and keeps a visual only for the pages that intersect the effective viewport,
//! with one viewport of margin above and below. Visuals that scroll out are kept in a small pool
//! and given the next page that scrolls in.
//!
//! Caching: a page's scene (its objects as drawing commands) is built once by the document and
//! kept for the recently used pages; a page visual records it into its composition content when
//! it renders, and the compositor keeps that content until the visual is invalidated (a new
//! page, a new size). Scrolling moves the visuals and records nothing.
//!
//! GPU page textures (`page_cache.rs`): a heavy page is drawn instead by tile visuals with a bitmap
//! cache, which the compositor renders once into off-screen render targets of the render backend
//! and then draws as textures, so that a frame of scrolling or of a zoom gesture replays none of
//! the page's commands. A zoom gesture scales the textures of the former zoom (each tile's render
//! transform); once the zoom has rested, the pages are drawn again at the new zoom and the former
//! textures are released by the compositor. The textures are counted by a budget of the media
//! frame contracts; a page they do not fit is drawn from its commands.

use crate::document::PdfDocument;
use crate::links::PdfLink;
use crate::page_cache::{
    distance_to, same_zoom, tile_grid, PageRequest, PageTextureCache, Tile, DEFAULT_PAGE_CACHE_BUDGET, MIN_CACHED_NODES,
    ZOOM_REST,
};
use crate::scene::PageScene;
use crate::text::{PdfSearchMatch, PdfTextSelection};
use ferroui_base::input::{
    InputElementImpl, InputElementImplExt, PointerEventArgs, PointerPressedEventArgs, PointerReleasedEventArgs,
};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{LayoutHelper, LayoutableImpl};
use ferroui_base::media::immutable::{ImmutablePen, ImmutableSolidColorBrush, ImmutableTransform};
use ferroui_base::media::{BitmapCache, BoxShadows, CacheMode, Color, DrawingContext, IBrush, IPen, ITransform};
use ferroui_base::reactive::Subscription;
use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Matrix, Point, Rect, Ref, RelativePoint, Size,
    StyledElementImpl, VisualImpl, VisualTreeAttachmentEventArgs, VisualImplExt,
};
use ferroui_controls::{Control, ControlImpl, Panel, PanelImpl};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

/// Device-independent pixels (1/96 inch) per point (1/72 inch).
pub(crate) const DIPS_PER_POINT: f64 = 96.0 / 72.0;
/// How many page visuals are kept for reuse.
const POOL: usize = 4;

/// The paper and the border of the pages.
type PageBrushes = (Option<Rc<dyn IBrush>>, Option<Rc<dyn IBrush>>);

/// What a click on a link of a page reports to the view.
pub(crate) type LinkHandler = Rc<dyn Fn(&PdfLink)>;

/// What a text selection change on a page reports to the view.
pub(crate) type SelectionHandler = Rc<dyn Fn(Option<PdfTextSelection>)>;

/// Minimum pointer movement in DIPs before a press becomes a text selection drag.
const DRAG_THRESHOLD_DIPS: f64 = 4.0;

/// Lays out and realizes the pages of a document. It is the `PART_PagesPresenter` of the
/// `PdfView` template and is not used on its own.
#[repr(C)]
pub struct PdfPagesPresenter {
    base: Panel,
    document: RefCell<Option<Rc<PdfDocument>>>,
    zoom: Cell<f64>,
    spacing: Cell<f64>,
    page_background: RefCell<Option<Rc<dyn IBrush>>>,
    page_border: RefCell<Option<Rc<dyn IBrush>>>,
    /// Every page's rectangle at the current zoom, in the presenter's coordinates.
    layout: RefCell<Vec<Rect>>,
    width: Cell<f64>,
    viewport: Cell<Option<Rect>>,
    realized: RefCell<BTreeMap<usize, Ref<PdfPageVisual>>>,
    pool: RefCell<Vec<Ref<PdfPageVisual>>>,
    on_link: RefCell<Option<LinkHandler>>,
    on_selection: RefCell<Option<SelectionHandler>>,
    viewport_subscription: RefCell<Option<Subscription>>,
    /// Whether heavy pages are drawn from GPU textures.
    cache_enabled: Cell<bool>,
    /// The bytes of the textures' budget.
    cache_budget: Cell<u64>,
    /// The pages drawn from textures and the budget: made by the first heavy page.
    textures: RefCell<Option<PageTextureCache>>,
    /// The tile visuals of the pages drawn from textures.
    tiles: RefCell<BTreeMap<usize, PageTiles>>,
    /// Active search matches and active match index for highlight overlays.
    search_matches: RefCell<Vec<PdfSearchMatch>>,
    active_match: Cell<Option<usize>>,
    /// Active text selection for highlight overlays.
    selection: Cell<Option<PdfTextSelection>>,
    /// Highlight overlays placed over realized pages (`z_index = 2`) only while search matches or
    /// a text selection exist on those pages.
    overlays: RefCell<BTreeMap<usize, Ref<PdfPageOverlay>>>,
    /// The cache mode of the tile visuals: made with the first tile.
    bitmap_cache: RefCell<Option<Ref<BitmapCache>>>,
    /// A zoom gesture: the zoom changed less than `ZOOM_REST` ago, and the textures of the former
    /// zoom are scaled.
    zooming: Cell<bool>,
    zoom_rest: RefCell<Option<Subscription>>,
}

/// The tile visuals of a page drawn from textures.
struct PageTiles {
    /// The zoom the tiles are drawn at.
    zoom: f64,
    visuals: Vec<(Tile, Ref<PdfPageTile>)>,
}

ferro_class!(PdfPagesPresenter: Panel);
ferroui_base::ferro_class_info!(PdfPagesPresenter { new: PdfPagesPresenter::new });
ferro_impl_classes!(PdfPagesPresenter: StyledElementImpl, InteractiveImpl, InputElementImpl, ControlImpl, PanelImpl);
ferro_impl_classes!(PdfPagesPresenter: FerroObjectImpl);

#[ferroui_base::ferro_override]
impl VisualImpl for PdfPagesPresenter {
    fn on_attached_to_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_attached_to_visual_tree(this, e);
        let weak = this.to_ref().downgrade();
        let subscription = this.effective_viewport_changed(move |args| {
            if let Some(this) = weak.upgrade() {
                this.on_viewport(args.effective_viewport());
            }
        });
        *this.viewport_subscription.borrow_mut() = Some(subscription);
    }

    fn on_detached_from_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_detached_from_visual_tree(this, e);
        drop(this.viewport_subscription.borrow_mut().take());
        // Detached, the compositor releases the textures, so their bytes go back to the budget. The
        // tile visuals stay (the children are not changed while the tree detaches them); the
        // next layout after an attach reserves their bytes again or removes them.
        this.zooming.set(false);
        drop(this.zoom_rest.borrow_mut().take());
        if let Some(cache) = this.textures.borrow_mut().as_mut() {
            cache.clear();
        }
    }
}

#[ferroui_base::ferro_override]
impl LayoutableImpl for PdfPagesPresenter {
    fn measure_override(this: &Self, available_size: Size) -> Size {
        this.update_layout(available_size.width);
        this.realize();
        this.update_textures();
        for (index, visual) in this.realized.borrow().iter() {
            if let Some(rect) = this.layout.borrow().get(*index) {
                visual.measure(rect.size());
            }
        }
        for page in this.tiles.borrow().values() {
            for (tile, visual) in &page.visuals {
                visual.measure(tile.rect.size());
            }
        }
        this.update_overlays();
        for (index, overlay) in this.overlays.borrow().iter() {
            if let Some(rect) = this.layout.borrow().get(*index) {
                overlay.measure(rect.size());
            }
        }
        this.extent()
    }

    fn arrange_override(this: &Self, final_size: Size) -> Size {
        this.update_layout(final_size.width);
        let layout = this.layout.borrow();
        for (index, visual) in this.realized.borrow().iter() {
            if let Some(rect) = layout.get(*index) {
                visual.arrange(*rect);
            }
        }
        // A tile keeps the size it was drawn at; the zoom since then scales it from its top left
        // corner, placed where that corner is in the page now.
        let zoom = this.zoom.get();
        for (index, page) in this.tiles.borrow().iter() {
            let Some(rect) = layout.get(*index) else { continue };
            let scale = zoom / page.zoom;
            for (tile, visual) in &page.visuals {
                visual.arrange(Rect::new(
                    rect.x + tile.rect.x * scale,
                    rect.y + tile.rect.y * scale,
                    tile.rect.width,
                    tile.rect.height,
                ));
                visual.set_zoom_scale(scale);
            }
        }
        for (index, overlay) in this.overlays.borrow().iter() {
            if let Some(rect) = layout.get(*index) {
                overlay.arrange(*rect);
            }
        }
        final_size
    }
}

impl PdfPagesPresenter {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Panel::construct(),
            document: RefCell::new(None),
            zoom: Cell::new(1.0),
            spacing: Cell::new(12.0),
            page_background: RefCell::new(None),
            page_border: RefCell::new(None),
            layout: RefCell::new(Vec::new()),
            width: Cell::new(0.0),
            viewport: Cell::new(None),
            realized: RefCell::new(BTreeMap::new()),
            pool: RefCell::new(Vec::new()),
            on_link: RefCell::new(None),
            on_selection: RefCell::new(None),
            viewport_subscription: RefCell::new(None),
            cache_enabled: Cell::new(true),
            cache_budget: Cell::new(DEFAULT_PAGE_CACHE_BUDGET),
            textures: RefCell::new(None),
            tiles: RefCell::new(BTreeMap::new()),
            search_matches: RefCell::new(Vec::new()),
            active_match: Cell::new(None),
            selection: Cell::new(None),
            overlays: RefCell::new(BTreeMap::new()),
            bitmap_cache: RefCell::new(None),
            zooming: Cell::new(false),
            zoom_rest: RefCell::new(None),
        }
    }

    /// Creates an empty presenter.
    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// The document whose pages are shown.
    pub fn document(&self) -> Option<Rc<PdfDocument>> {
        self.document.borrow().clone()
    }

    pub(crate) fn set_document(&self, document: Option<Rc<PdfDocument>>) {
        *self.document.borrow_mut() = document;
        self.clear_textures();
        self.search_matches.borrow_mut().clear();
        self.active_match.set(None);
        self.selection.set(None);
        self.clear_overlays();
        let realized = std::mem::take(&mut *self.realized.borrow_mut());
        let children = self.children();
        for (_, visual) in realized {
            children.remove(visual.clone().upcast::<Control>());
        }
        self.pool.borrow_mut().clear();
        self.layout.borrow_mut().clear();
        self.invalidate_measure();
    }

    pub(crate) fn set_zoom(&self, zoom: f64) {
        if (self.zoom.get() - zoom).abs() > f64::EPSILON {
            self.zoom.set(zoom);
            // While pages are drawn from textures, a change of the zoom begins or continues a
            // gesture: the textures are scaled until the zoom rests.
            if !self.tiles.borrow().is_empty() || self.zooming.get() {
                self.zooming.set(true);
                let weak = self.to_ref().downgrade();
                let rest = DispatcherTimer::run_once(
                    move || {
                        if let Some(this) = weak.upgrade() {
                            this.end_zoom();
                        }
                    },
                    ZOOM_REST,
                    DispatcherPriority::BACKGROUND,
                );
                // The timer of the former change is stopped as it is dropped.
                *self.zoom_rest.borrow_mut() = Some(rest);
            }
            self.invalidate_measure();
        }
    }

    /// The zoom rested: the pages are drawn again at it.
    pub(crate) fn end_zoom(&self) {
        if self.zooming.replace(false) {
            self.invalidate_measure();
        }
    }

    /// Whether heavy pages are drawn from GPU textures (`PdfView::IsPageCacheEnabled`).
    pub(crate) fn set_page_cache_enabled(&self, enabled: bool) {
        if self.cache_enabled.replace(enabled) != enabled {
            if !enabled {
                self.clear_textures();
            }
            self.invalidate_measure();
        }
    }

    /// The bytes the textures of the pages may take.
    pub(crate) fn set_page_cache_budget(&self, bytes: u64) {
        if self.cache_budget.replace(bytes) != bytes {
            self.clear_textures();
            self.textures.borrow_mut().take();
            self.invalidate_measure();
        }
    }

    /// The pages drawn from GPU textures now, for the tests and for diagnostics.
    pub fn textured_pages(&self) -> Vec<usize> {
        self.tiles.borrow().keys().copied().collect()
    }

    /// The bytes the textures of the pages take in the budget now.
    pub fn page_cache_bytes(&self) -> u64 {
        self.textures.borrow().as_ref().map_or(0, |cache| cache.usage().bytes)
    }

    pub(crate) fn set_spacing(&self, spacing: f64) {
        self.spacing.set(spacing.max(0.0));
        self.invalidate_measure();
    }

    pub(crate) fn set_page_brushes(&self, background: Option<Rc<dyn IBrush>>, border: Option<Rc<dyn IBrush>>) {
        *self.page_background.borrow_mut() = background;
        *self.page_border.borrow_mut() = border;
        for visual in self.realized.borrow().values() {
            visual.invalidate_visual();
        }
    }

    pub(crate) fn set_link_handler(&self, handler: Option<LinkHandler>) {
        *self.on_link.borrow_mut() = handler;
    }

    pub(crate) fn set_selection_handler(&self, handler: Option<SelectionHandler>) {
        *self.on_selection.borrow_mut() = handler;
    }

    pub(crate) fn set_search_highlights(&self, matches: Vec<PdfSearchMatch>, active: Option<usize>) {
        *self.search_matches.borrow_mut() = matches;
        self.active_match.set(active);
        self.update_overlays();
        self.invalidate_arrange();
    }

    pub(crate) fn set_selection(&self, selection: Option<PdfTextSelection>) {
        if self.selection.replace(selection) != selection {
            self.update_overlays();
            self.invalidate_arrange();
        }
    }

    /// The number of active highlight overlay visuals (zero when no search or selection is shown).
    #[cfg(test)]
    pub(crate) fn overlay_count(&self) -> usize {
        self.overlays.borrow().len()
    }

    /// The rectangle of a page in the presenter's coordinates, at the current zoom.
    pub fn page_bounds(&self, index: usize) -> Option<Rect> {
        if self.layout.borrow().is_empty() {
            self.update_layout(self.bounds().width);
        }
        self.layout.borrow().get(index).copied()
    }

    /// The pages that have a visual now, for the tests and for diagnostics.
    pub fn realized_pages(&self) -> Vec<usize> {
        self.realized.borrow().keys().copied().collect()
    }

    /// The index of the page at a vertical offset of the presenter.
    pub fn page_at(&self, y: f64) -> Option<usize> {
        let layout = self.layout.borrow();
        if layout.is_empty() {
            return None;
        }
        let index = layout.partition_point(|rect| rect.y + rect.height < y);
        Some(index.min(layout.len() - 1))
    }

    fn extent(&self) -> Size {
        let layout = self.layout.borrow();
        let spacing = self.spacing.get();
        let height = layout.last().map_or(0.0, |rect| rect.y + rect.height + spacing);
        Size::new(self.width.get(), height)
    }

    /// Computes the pages' rectangles: a centred column, `spacing` around and between pages.
    fn update_layout(&self, available_width: f64) {
        let Some(document) = self.document() else {
            self.layout.borrow_mut().clear();
            self.width.set(0.0);
            return;
        };
        let zoom = self.zoom.get();
        let spacing = self.spacing.get();
        let sizes: Vec<Size> = (0..document.page_count())
            .map(|index| {
                let size = document.page_size(index).unwrap_or_default();
                Size::new(size.width * DIPS_PER_POINT * zoom, size.height * DIPS_PER_POINT * zoom)
            })
            .collect();
        let widest = sizes.iter().map(|size| size.width).fold(0.0, f64::max);
        let width = (widest + 2.0 * spacing).max(if available_width.is_finite() { available_width } else { 0.0 });
        let mut y = spacing;
        let mut layout = Vec::with_capacity(sizes.len());
        for size in sizes {
            let x = ((width - size.width) / 2.0).max(spacing);
            layout.push(Rect::new(x, y, size.width, size.height));
            y += size.height + spacing;
        }
        self.width.set(width);
        *self.layout.borrow_mut() = layout;
    }

    pub(crate) fn on_viewport(&self, viewport: Rect) {
        let previous = self.viewport.replace(Some(viewport));
        if previous.map(|previous| self.visible_range(previous)) != Some(self.visible_range(viewport))
            || self.tiles_moved(viewport)
        {
            self.invalidate_measure();
        }
    }

    /// The window the tiles of a page are made for: the viewport and as much again on every side.
    fn tile_window(viewport: Rect) -> Rect {
        Rect::new(
            viewport.x - viewport.width,
            viewport.y - viewport.height,
            3.0 * viewport.width,
            3.0 * viewport.height,
        )
    }

    /// The tiles a page drawn at `drawn_zoom` needs for the viewport, its rectangle at the current
    /// zoom being `rect`.
    fn wanted_tiles(&self, document: &PdfDocument, index: usize, rect: Rect, viewport: Rect, drawn_zoom: f64) -> Vec<Tile> {
        let Some(points) = document.page_size(index) else { return Vec::new() };
        let size = Size::new(points.width * DIPS_PER_POINT * drawn_zoom, points.height * DIPS_PER_POINT * drawn_zoom);
        // The window in the coordinates of the page at the zoom it is drawn at.
        let scale = self.zoom.get() / drawn_zoom;
        let window = Self::tile_window(viewport);
        let local = Rect::new(
            (window.x - rect.x) / scale,
            (window.y - rect.y) / scale,
            window.width / scale,
            window.height / scale,
        );
        tile_grid(size, LayoutHelper::get_layout_scale(self), local)
    }

    /// Whether a page drawn from textures needs other tiles for this viewport (a large page cut
    /// into tiles, scrolled within).
    fn tiles_moved(&self, viewport: Rect) -> bool {
        if self.zooming.get() {
            return false;
        }
        let Some(document) = self.document() else { return false };
        let layout = self.layout.borrow();
        self.tiles.borrow().iter().any(|(index, page)| {
            let Some(rect) = layout.get(*index) else { return false };
            let wanted = self.wanted_tiles(&document, *index, *rect, viewport, page.zoom);
            wanted.len() != page.visuals.len()
                || wanted.iter().zip(&page.visuals).any(|(tile, (shown, _))| tile.id != shown.id || tile.pixels != shown.pixels)
        })
    }

    /// Decides which realized pages are drawn from textures and gives them their tile visuals.
    fn update_textures(&self) {
        let (Some(document), Some(viewport)) = (self.document(), self.viewport.get()) else {
            self.clear_textures();
            return;
        };
        // Before the first viewport, and with the cache turned off, every page is drawn from its
        // commands.
        if viewport.width <= 0.0 || viewport.height <= 0.0 || !self.cache_enabled.get() {
            self.clear_textures();
            return;
        }
        let zoom = self.zoom.get();
        let zooming = self.zooming.get();
        let scaling = LayoutHelper::get_layout_scale(self);
        let mut requests = Vec::new();
        {
            let layout = self.layout.borrow();
            let tiles = self.tiles.borrow();
            for (index, visual) in self.realized.borrow().iter() {
                let Some(rect) = layout.get(*index) else { continue };
                if !visual.is_heavy() {
                    continue;
                }
                let shown = tiles.get(index);
                let request = match shown {
                    // During a gesture a page keeps the tiles it has, scaled.
                    Some(page) if zooming => PageRequest {
                        page: *index,
                        zoom: page.zoom,
                        scaling,
                        distance: distance_to(*rect, viewport),
                        tiles: page.visuals.iter().map(|(tile, _)| *tile).collect(),
                    },
                    // A page without textures stays drawn from its commands until the zoom rests.
                    None if zooming => continue,
                    _ => {
                        let drawn_zoom = shown.map(|page| page.zoom).filter(|drawn| same_zoom(*drawn, zoom)).unwrap_or(zoom);
                        PageRequest {
                            page: *index,
                            zoom: drawn_zoom,
                            scaling,
                            distance: distance_to(*rect, viewport),
                            tiles: self.wanted_tiles(&document, *index, *rect, viewport, drawn_zoom),
                        }
                    }
                };
                requests.push(request);
            }
        }
        if requests.is_empty() && self.textures.borrow().is_none() {
            return;
        }
        let granted = {
            let mut textures = self.textures.borrow_mut();
            let cache = textures.get_or_insert_with(|| PageTextureCache::new(self.cache_budget.get()));
            let granted = cache.update(requests);
            granted
                .into_iter()
                .filter_map(|page| cache.page(page).map(|(zoom, tiles)| (page, zoom, tiles)))
                .collect::<Vec<_>>()
        };
        self.show_tiles(&granted);
    }

    /// Makes the tile visuals match the pages drawn from textures: `granted` lists each page, the
    /// zoom its tiles are drawn at and its tiles.
    fn show_tiles(&self, granted: &[(usize, f64, Vec<Tile>)]) {
        let mut removed: Vec<Ref<PdfPageTile>> = Vec::new();
        let mut added: Vec<Ref<PdfPageTile>> = Vec::new();
        {
            let mut tiles = self.tiles.borrow_mut();
            tiles.retain(|index, page| {
                let keep = granted.iter().any(|(granted, zoom, _)| granted == index && *zoom == page.zoom);
                if !keep {
                    removed.extend(page.visuals.drain(..).map(|(_, visual)| visual));
                }
                keep
            });
            let document = self.document();
            let realized = self.realized.borrow();
            for (index, zoom, wanted) in granted {
                let scene = realized.get(index).and_then(|visual| visual.scene());
                let points = document.as_ref().and_then(|document| document.page_size(*index));
                let (Some(scene), Some(points)) = (scene, points) else { continue };
                let page_size = Size::new(points.width * DIPS_PER_POINT * zoom, points.height * DIPS_PER_POINT * zoom);
                let page = tiles.entry(*index).or_insert_with(|| PageTiles { zoom: *zoom, visuals: Vec::new() });
                let mut kept = Vec::with_capacity(wanted.len());
                for (tile, visual) in page.visuals.drain(..) {
                    if wanted.iter().any(|wanted| wanted.id == tile.id && wanted.pixels == tile.pixels) {
                        kept.push((tile, visual));
                    } else {
                        removed.push(visual);
                    }
                }
                for tile in wanted {
                    if kept.iter().any(|(shown, _)| shown.id == tile.id) {
                        continue;
                    }
                    let visual = PdfPageTile::new();
                    visual.set_tile(scene.clone(), page_size, tile.rect);
                    visual.set_cache_mode(self.bitmap_cache().upcast::<CacheMode>());
                    visual.set_is_hit_test_visible(false);
                    // Over the page visuals, whatever the order the pages were realized in.
                    visual.set_z_index(1);
                    added.push(visual.clone());
                    kept.push((*tile, visual));
                }
                kept.sort_by_key(|(tile, _)| wanted.iter().position(|wanted| wanted.id == tile.id));
                page.visuals = kept;
            }
        }
        let children = self.children();
        for visual in removed {
            children.remove(visual.upcast::<Control>());
        }
        for visual in added {
            children.add(visual.upcast::<Control>());
        }
        let tiles = self.tiles.borrow();
        for (index, visual) in self.realized.borrow().iter() {
            visual.set_textured(tiles.contains_key(index));
        }
    }

    /// The pages are drawn from their commands again, and their textures are given back.
    fn clear_textures(&self) {
        let tiles = std::mem::take(&mut *self.tiles.borrow_mut());
        if !tiles.is_empty() {
            let children = self.children();
            for (_, page) in tiles {
                for (_, visual) in page.visuals {
                    children.remove(visual.upcast::<Control>());
                }
            }
        }
        if let Some(cache) = self.textures.borrow_mut().as_mut() {
            cache.clear();
        }
        for visual in self.realized.borrow().values() {
            visual.set_textured(false);
        }
    }

    /// The bitmap cache the tiles share: each tile is rendered once into a texture at the scaling
    /// of the window.
    fn bitmap_cache(&self) -> Ref<BitmapCache> {
        self.bitmap_cache.borrow_mut().get_or_insert_with(BitmapCache::new).clone()
    }

    /// The pages within the viewport and one viewport of margin above and below it.
    fn visible_range(&self, viewport: Rect) -> std::ops::Range<usize> {
        let layout = self.layout.borrow();
        if layout.is_empty() {
            return 0..0;
        }
        let top = viewport.y - viewport.height;
        let bottom = viewport.y + 2.0 * viewport.height;
        let first = layout.partition_point(|rect| rect.y + rect.height < top);
        let last = layout.partition_point(|rect| rect.y <= bottom);
        first.min(layout.len())..last.max(first).min(layout.len())
    }

    /// Gives a visual to every page in the visible range and takes it from the others.
    fn realize(&self) {
        let Some(document) = self.document() else { return };
        let range = match self.viewport.get() {
            Some(viewport) if viewport.width > 0.0 || viewport.height > 0.0 => self.visible_range(viewport),
            // Before the first viewport: the first pages.
            _ => 0..document.page_count().min(2),
        };
        let children = self.children();
        let stale: Vec<usize> = self.realized.borrow().keys().copied().filter(|index| !range.contains(index)).collect();
        for index in stale {
            if let Some(visual) = self.realized.borrow_mut().remove(&index) {
                children.remove(visual.clone().upcast::<Control>());
                visual.set_page(None, index);
                let mut pool = self.pool.borrow_mut();
                if pool.len() < POOL {
                    pool.push(visual);
                }
            }
        }
        for index in range {
            if self.realized.borrow().contains_key(&index) {
                continue;
            }
            let visual = self.pool.borrow_mut().pop().unwrap_or_else(PdfPageVisual::new);
            visual.set_owner(self.to_ref().downgrade());
            visual.set_page(Some(document.clone()), index);
            children.add(visual.clone().upcast::<Control>());
            self.realized.borrow_mut().insert(index, visual);
        }
    }

    fn page_brushes(&self) -> PageBrushes {
        (self.page_background.borrow().clone(), self.page_border.borrow().clone())
    }

    fn link_clicked(&self, link: &PdfLink) {
        let handler = self.on_link.borrow().clone();
        if let Some(handler) = handler {
            handler(link);
        }
    }

    fn selection_changed(&self, selection: Option<PdfTextSelection>) {
        self.set_selection(selection);
        let handler = self.on_selection.borrow().clone();
        if let Some(handler) = handler {
            handler(selection);
        }
    }

    fn clear_overlays(&self) {
        let overlays = std::mem::take(&mut *self.overlays.borrow_mut());
        if !overlays.is_empty() {
            let children = self.children();
            for (_, overlay) in overlays {
                children.remove(overlay.upcast::<Control>());
            }
        }
    }

    /// Synchronizes highlight overlays over realized pages. When neither search matches nor a
    /// text selection are active, removes all overlays so normal scrolling/zooming incurs zero
    /// overhead.
    fn update_overlays(&self) {
        let matches = self.search_matches.borrow();
        let selection = self.selection.get().filter(|sel| !sel.is_empty());
        if matches.is_empty() && selection.is_none() {
            drop(matches);
            self.clear_overlays();
            return;
        }
        let Some(document) = self.document() else {
            drop(matches);
            self.clear_overlays();
            return;
        };
        let active = self.active_match.get();
        let realized_pages: Vec<usize> = self.realized.borrow().keys().copied().collect();
        struct PageOverlaySpec {
            page_size: Size,
            normal_matches: Vec<Rect>,
            active_matches: Vec<Rect>,
            selection_rects: Vec<Rect>,
        }
        let mut desired: BTreeMap<usize, PageOverlaySpec> = BTreeMap::new();
        for page_index in realized_pages {
            let Some(page_size) = document.page_size(page_index) else { continue };
            let mut normal_matches = Vec::new();
            let mut active_matches = Vec::new();
            for (idx, item) in matches.iter().enumerate() {
                if item.page_index == page_index {
                    if active == Some(idx) {
                        active_matches.extend_from_slice(&item.bounds);
                    } else {
                        normal_matches.extend_from_slice(&item.bounds);
                    }
                }
            }
            let selection_rects = match selection {
                Some(sel) if sel.page_index == page_index => {
                    document.get_page(page_index).map(|p| p.text_rects(sel.start_char, sel.len())).unwrap_or_default()
                }
                _ => Vec::new(),
            };
            if !normal_matches.is_empty() || !active_matches.is_empty() || !selection_rects.is_empty() {
                desired.insert(page_index, PageOverlaySpec { page_size, normal_matches, active_matches, selection_rects });
            }
        }
        drop(matches);

        let mut removed = Vec::new();
        let mut added = Vec::new();
        {
            let mut overlays = self.overlays.borrow_mut();
            overlays.retain(|index, overlay| {
                let keep = desired.contains_key(index);
                if !keep {
                    removed.push(overlay.clone());
                }
                keep
            });
            for (index, spec) in desired {
                let overlay = overlays.entry(index).or_insert_with(|| {
                    let overlay = PdfPageOverlay::new();
                    overlay.set_is_hit_test_visible(false);
                    overlay.set_z_index(2);
                    added.push(overlay.clone());
                    overlay
                });
                overlay.set_highlights(spec.page_size, spec.normal_matches, spec.active_matches, spec.selection_rects);
            }
        }
        let children = self.children();
        for overlay in removed {
            children.remove(overlay.upcast::<Control>());
        }
        for overlay in added {
            children.add(overlay.upcast::<Control>());
        }
    }
}

/// The presenter that owns a page visual.
type WeakPresenter = ferroui_base::WeakRef<PdfPagesPresenter>;

/// One realized page: draws the paper and the page's scene (or the paper alone under the tiles
/// of a page drawn from textures), and reports clicks on its links and drag text selections.
#[repr(C)]
pub struct PdfPageVisual {
    base: Control,
    document: RefCell<Option<Rc<PdfDocument>>>,
    index: Cell<usize>,
    scene: RefCell<Option<Rc<PageScene>>>,
    /// The drawing commands of the scene (`PageScene::count`).
    nodes: Cell<usize>,
    /// Whether tiles draw the scene over this visual.
    textured: Cell<bool>,
    links: RefCell<Option<Vec<PdfLink>>>,
    owner: RefCell<Option<WeakPresenter>>,
    drag_anchor_point: Cell<Option<Point>>,
    drag_anchor_char: Cell<Option<usize>>,
    dragging: Cell<bool>,
}

ferro_class!(PdfPageVisual: Control);
ferroui_base::ferro_class_info!(PdfPageVisual { new: PdfPageVisual::new });
ferro_impl_classes!(PdfPageVisual: StyledElementImpl, InteractiveImpl, ControlImpl, LayoutableImpl);
ferro_impl_classes!(PdfPageVisual: FerroObjectImpl);

#[ferroui_base::ferro_override]
impl VisualImpl for PdfPageVisual {
    fn render(this: &Self, context: &mut DrawingContext) {
        let bounds = Rect::from_size(this.bounds().size());
        let (background, border) = this.owner().map(|owner| owner.page_brushes()).unwrap_or((None, None));
        let background: Rc<dyn IBrush> =
            background.unwrap_or_else(|| Rc::new(ImmutableSolidColorBrush::new(Color::from_rgb(255, 255, 255))));
        let pen: Option<Rc<dyn IPen>> = border.and_then(|brush| {
            let color = brush.as_solid_color_brush().map(|solid| solid.color())?;
            Some(Rc::new(ImmutablePen::with_brush(Some(Rc::new(ImmutableSolidColorBrush::new(color))), 1.0)) as Rc<dyn IPen>)
        });
        context.draw_rectangle(Some(&background), pen.as_ref(), bounds, 0.0, 0.0, &BoxShadows::default());
        if this.textured.get() {
            return;
        }
        let scene = this.scene.borrow().clone();
        if let Some(scene) = scene {
            if scene.size.width > 0.0 && scene.size.height > 0.0 {
                let clip = context.push_clip(bounds);
                let scale = context.push_transform(Matrix::new(
                    bounds.width / scene.size.width,
                    0.0,
                    0.0,
                    bounds.height / scene.size.height,
                    0.0,
                    0.0,
                ));
                scene.draw(context);
                context.pop(scale);
                context.pop(clip);
            }
        }
    }
}

#[ferroui_base::ferro_override]
impl InputElementImpl for PdfPageVisual {
    fn on_pointer_pressed(this: &Self, e: &PointerPressedEventArgs) {
        Self::parent_on_pointer_pressed(this, e);
        if e.handled() || !e.get_current_point(Some(this)).properties.is_left_button_pressed {
            return;
        }
        let position = e.get_position(Some(this));
        this.drag_anchor_point.set(Some(position));
        this.drag_anchor_char.set(this.char_index_at(position, 6.0));
        this.dragging.set(false);
    }

    fn on_pointer_moved(this: &Self, e: &PointerEventArgs) {
        Self::parent_on_pointer_moved(this, e);
        let Some(anchor_pt) = this.drag_anchor_point.get() else { return };
        if !e.get_current_point(Some(this)).properties.is_left_button_pressed {
            this.drag_anchor_point.set(None);
            this.drag_anchor_char.set(None);
            this.dragging.set(false);
            return;
        }
        let position = e.get_position(Some(this));
        let dx = position.x - anchor_pt.x;
        let dy = position.y - anchor_pt.y;
        if !this.dragging.get() && (dx * dx + dy * dy).sqrt() >= DRAG_THRESHOLD_DIPS {
            this.dragging.set(true);
        }
        if this.dragging.get() {
            let anchor_char = this.drag_anchor_char.get().or_else(|| {
                let found = this.char_index_at(anchor_pt, 10.0);
                this.drag_anchor_char.set(found);
                found
            });
            if let (Some(anchor), Some(focus), Some(owner)) =
                (anchor_char, this.char_index_at(position, 10.0), this.owner())
            {
                let (lo, hi) = if anchor <= focus { (anchor, focus + 1) } else { (focus, anchor + 1) };
                owner.selection_changed(Some(PdfTextSelection::normalized(this.index.get(), lo, hi)));
                e.set_handled(true);
            }
        }
    }

    fn on_pointer_released(this: &Self, e: &PointerReleasedEventArgs) {
        Self::parent_on_pointer_released(this, e);
        let was_dragging = this.dragging.replace(false);
        this.drag_anchor_point.set(None);
        this.drag_anchor_char.set(None);
        if e.handled() {
            return;
        }
        if was_dragging {
            e.set_handled(true);
            return;
        }
        let position = e.get_position(Some(this));
        if let Some(link) = this.link_at(position) {
            if let Some(owner) = this.owner() {
                owner.link_clicked(&link);
                e.set_handled(true);
            }
        } else if let Some(owner) = this.owner() {
            owner.selection_changed(None);
        }
    }
}

impl PdfPageVisual {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            document: RefCell::new(None),
            index: Cell::new(0),
            scene: RefCell::new(None),
            nodes: Cell::new(0),
            textured: Cell::new(false),
            links: RefCell::new(None),
            owner: RefCell::new(None),
            drag_anchor_point: Cell::new(None),
            drag_anchor_char: Cell::new(None),
            dragging: Cell::new(false),
        }
    }

    /// Creates a visual without a page.
    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// The index of the page it shows.
    pub fn page_index(&self) -> usize {
        self.index.get()
    }

    fn owner(&self) -> Option<Ref<PdfPagesPresenter>> {
        self.owner.borrow().as_ref().and_then(|owner| owner.upgrade())
    }

    fn set_owner(&self, owner: ferroui_base::WeakRef<PdfPagesPresenter>) {
        *self.owner.borrow_mut() = Some(owner);
    }

    /// Shows a page, building its scene now (in layout, not while rendering).
    fn set_page(&self, document: Option<Rc<PdfDocument>>, index: usize) {
        self.index.set(index);
        let scene = document.as_ref().and_then(|document| document.scene(index));
        self.nodes.set(scene.as_ref().map_or(0, |scene| scene.count()));
        self.textured.set(false);
        *self.scene.borrow_mut() = scene;
        *self.links.borrow_mut() = None;
        *self.document.borrow_mut() = document;
        self.invalidate_visual();
    }

    /// The scene of the page.
    fn scene(&self) -> Option<Rc<PageScene>> {
        self.scene.borrow().clone()
    }

    /// Whether the page has enough drawing commands to be drawn from textures.
    fn is_heavy(&self) -> bool {
        self.nodes.get() >= MIN_CACHED_NODES
    }

    /// Tiles draw the scene (`true`), or this visual does.
    fn set_textured(&self, textured: bool) {
        if self.textured.replace(textured) != textured {
            self.invalidate_visual();
        }
    }

    /// The link under a point of the visual.
    fn link_at(&self, position: Point) -> Option<PdfLink> {
        let document = self.document.borrow().clone()?;
        let size = document.page_size(self.index.get())?;
        let bounds = self.bounds();
        if size.width <= 0.0 || size.height <= 0.0 || bounds.width <= 0.0 {
            return None;
        }
        // Links are read when first needed and kept with the visual.
        if self.links.borrow().is_none() {
            let links = document.get_page(self.index.get()).map(|page| page.links()).unwrap_or_default();
            *self.links.borrow_mut() = Some(links);
        }
        let point = Point::new(position.x * size.width / bounds.width, position.y * size.height / bounds.height);
        self.links.borrow().as_ref()?.iter().find(|link| link.bounds.contains(point)).cloned()
    }

    /// The text character index under a visual-space point, within `tolerance` PDF points.
    fn char_index_at(&self, position: Point, tolerance: f64) -> Option<usize> {
        let document = self.document.borrow().clone()?;
        let size = document.page_size(self.index.get())?;
        let bounds = self.bounds();
        if size.width <= 0.0 || size.height <= 0.0 || bounds.width <= 0.0 || bounds.height <= 0.0 {
            return None;
        }
        let point = Point::new(position.x * size.width / bounds.width, position.y * size.height / bounds.height);
        document.get_page(self.index.get())?.char_index_at(point, tolerance)
    }
}

/// Renders search match and text selection highlight rectangles above both vector pages and GPU
/// cached tiles (`z_index = 2`).
#[repr(C)]
pub struct PdfPageOverlay {
    base: Control,
    page_size: Cell<Size>,
    normal_matches: RefCell<Vec<Rect>>,
    active_matches: RefCell<Vec<Rect>>,
    selection_rects: RefCell<Vec<Rect>>,
}

ferro_class!(PdfPageOverlay: Control);
ferroui_base::ferro_class_info!(PdfPageOverlay { new: PdfPageOverlay::new });
ferro_impl_classes!(PdfPageOverlay: StyledElementImpl, InteractiveImpl, InputElementImpl, ControlImpl, LayoutableImpl);
ferro_impl_classes!(PdfPageOverlay: FerroObjectImpl);

#[ferroui_base::ferro_override]
impl VisualImpl for PdfPageOverlay {
    fn render(this: &Self, context: &mut DrawingContext) {
        let page_size = this.page_size.get();
        let bounds = Rect::from_size(this.bounds().size());
        if page_size.width <= 0.0 || page_size.height <= 0.0 || bounds.width <= 0.0 || bounds.height <= 0.0 {
            return;
        }
        let sx = bounds.width / page_size.width;
        let sy = bounds.height / page_size.height;
        let clip = context.push_clip(bounds);
        let scale = context.push_transform(Matrix::new(sx, 0.0, 0.0, sy, 0.0, 0.0));
        let shadows = BoxShadows::default();

        let normal = this.normal_matches.borrow();
        if !normal.is_empty() {
            let brush: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(Color::from_argb(110, 255, 224, 51)));
            for rect in normal.iter() {
                context.draw_rectangle(Some(&brush), None, *rect, 0.0, 0.0, &shadows);
            }
        }
        let active = this.active_matches.borrow();
        if !active.is_empty() {
            let brush: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(Color::from_argb(150, 255, 149, 0)));
            for rect in active.iter() {
                context.draw_rectangle(Some(&brush), None, *rect, 0.0, 0.0, &shadows);
            }
        }
        let selection = this.selection_rects.borrow();
        if !selection.is_empty() {
            let brush: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(Color::from_argb(96, 38, 132, 255)));
            for rect in selection.iter() {
                context.draw_rectangle(Some(&brush), None, *rect, 0.0, 0.0, &shadows);
            }
        }

        context.pop(scale);
        context.pop(clip);
    }
}

impl PdfPageOverlay {
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            page_size: Cell::new(Size::default()),
            normal_matches: RefCell::new(Vec::new()),
            active_matches: RefCell::new(Vec::new()),
            selection_rects: RefCell::new(Vec::new()),
        }
    }

    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    fn set_highlights(
        &self,
        page_size: Size,
        normal_matches: Vec<Rect>,
        active_matches: Vec<Rect>,
        selection_rects: Vec<Rect>,
    ) {
        self.page_size.set(page_size);
        *self.normal_matches.borrow_mut() = normal_matches;
        *self.active_matches.borrow_mut() = active_matches;
        *self.selection_rects.borrow_mut() = selection_rects;
        self.invalidate_visual();
    }
}

/// A tile of a page drawn from textures: draws its part of the page's scene, at the zoom the tile
/// was made for. Its bitmap cache makes the compositor render it once into a texture of the
/// render backend; the presenter places and scales it, and it takes no input (the page visual
/// under it does).
#[repr(C)]
pub struct PdfPageTile {
    base: Control,
    scene: RefCell<Option<Rc<PageScene>>>,
    /// The page's size in device-independent pixels at the zoom of the tile.
    page_size: Cell<Size>,
    /// The tile's rectangle in the page, in the same coordinates.
    rect: Cell<Rect>,
    /// The scale of its render transform.
    scale: Cell<f64>,
}

ferro_class!(PdfPageTile: Control);
ferroui_base::ferro_class_info!(PdfPageTile { new: PdfPageTile::new });
ferro_impl_classes!(PdfPageTile: StyledElementImpl, InteractiveImpl, InputElementImpl, ControlImpl, LayoutableImpl);
ferro_impl_classes!(PdfPageTile: FerroObjectImpl);

#[ferroui_base::ferro_override]
impl VisualImpl for PdfPageTile {
    fn render(this: &Self, context: &mut DrawingContext) {
        let Some(scene) = this.scene.borrow().clone() else { return };
        let (page, rect) = (this.page_size.get(), this.rect.get());
        if scene.size.width <= 0.0 || scene.size.height <= 0.0 || rect.width <= 0.0 || rect.height <= 0.0 {
            return;
        }
        let clip = context.push_clip(Rect::from_size(rect.size()));
        // Points of the page to the tile's pixels: the page's scale, then the tile's offset.
        let transform = context.push_transform(Matrix::new(
            page.width / scene.size.width,
            0.0,
            0.0,
            page.height / scene.size.height,
            -rect.x,
            -rect.y,
        ));
        scene.draw(context);
        context.pop(transform);
        context.pop(clip);
    }
}

impl PdfPageTile {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            scene: RefCell::new(None),
            page_size: Cell::new(Size::default()),
            rect: Cell::new(Rect::default()),
            scale: Cell::new(1.0),
        }
    }

    /// Creates a tile without a page.
    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.set_render_transform_origin(RelativePoint::TOP_LEFT);
        this
    }

    fn set_tile(&self, scene: Rc<PageScene>, page_size: Size, rect: Rect) {
        *self.scene.borrow_mut() = Some(scene);
        self.page_size.set(page_size);
        self.rect.set(rect);
        self.invalidate_visual();
    }

    /// Scales the tile from its top left corner: the zoom changed since it was drawn.
    fn set_zoom_scale(&self, scale: f64) {
        if self.scale.replace(scale) == scale {
            return;
        }
        let transform: Option<Rc<dyn ITransform>> = if (scale - 1.0).abs() < 1e-9 {
            None
        } else {
            Some(Rc::new(ImmutableTransform::new(Matrix::create_scale(scale, scale))))
        };
        self.set_render_transform(transform);
    }
}
