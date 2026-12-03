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

use crate::document::PdfDocument;
use crate::links::PdfLink;
use crate::scene::PageScene;
use ferroui_base::input::{InputElementImpl, InputElementImplExt, PointerReleasedEventArgs};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::immutable::{ImmutablePen, ImmutableSolidColorBrush};
use ferroui_base::media::{BoxShadows, Color, DrawingContext, IBrush, IPen};
use ferroui_base::reactive::Subscription;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Matrix, Point, Rect, Ref, Size, StyledElementImpl,
    VisualImpl, VisualTreeAttachmentEventArgs, VisualImplExt,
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
    viewport_subscription: RefCell<Option<Subscription>>,
}

ferro_class!(PdfPagesPresenter: Panel);
ferroui_base::ferro_class_info!(PdfPagesPresenter { new: PdfPagesPresenter::new });
ferro_impl_classes!(PdfPagesPresenter: StyledElementImpl, InteractiveImpl, InputElementImpl, ControlImpl, PanelImpl);
ferro_impl_classes!(PdfPagesPresenter: FerroObjectImpl);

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
    }
}

impl LayoutableImpl for PdfPagesPresenter {
    fn measure_override(this: &Self, available_size: Size) -> Size {
        this.update_layout(available_size.width);
        this.realize();
        for (index, visual) in this.realized.borrow().iter() {
            if let Some(rect) = this.layout.borrow().get(*index) {
                visual.measure(rect.size());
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
        final_size
    }
}

impl PdfPagesPresenter {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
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
            viewport_subscription: RefCell::new(None),
        }
    }

    /// Creates an empty presenter.
    pub fn new() -> Ref<Self> {
        instantiate(Self::construct())
    }

    /// The document whose pages are shown.
    pub fn document(&self) -> Option<Rc<PdfDocument>> {
        self.document.borrow().clone()
    }

    pub(crate) fn set_document(&self, document: Option<Rc<PdfDocument>>) {
        *self.document.borrow_mut() = document;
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
            self.invalidate_measure();
        }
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

    fn on_viewport(&self, viewport: Rect) {
        let previous = self.viewport.replace(Some(viewport));
        if previous.map(|previous| self.visible_range(previous)) != Some(self.visible_range(viewport)) {
            self.invalidate_measure();
        }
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
}

/// The presenter that owns a page visual.
type WeakPresenter = ferroui_base::WeakRef<PdfPagesPresenter>;

/// One realized page: draws the page's scene, and reports clicks on its links.
#[repr(C)]
pub struct PdfPageVisual {
    base: Control,
    document: RefCell<Option<Rc<PdfDocument>>>,
    index: Cell<usize>,
    scene: RefCell<Option<Rc<PageScene>>>,
    links: RefCell<Option<Vec<PdfLink>>>,
    owner: RefCell<Option<WeakPresenter>>,
}

ferro_class!(PdfPageVisual: Control);
ferroui_base::ferro_class_info!(PdfPageVisual { new: PdfPageVisual::new });
ferro_impl_classes!(PdfPageVisual: StyledElementImpl, InteractiveImpl, ControlImpl, LayoutableImpl);
ferro_impl_classes!(PdfPageVisual: FerroObjectImpl);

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

impl InputElementImpl for PdfPageVisual {
    fn on_pointer_released(this: &Self, e: &PointerReleasedEventArgs) {
        Self::parent_on_pointer_released(this, e);
        if e.handled() {
            return;
        }
        let position = e.get_position(Some(this));
        if let Some(link) = this.link_at(position) {
            if let Some(owner) = this.owner() {
                owner.link_clicked(&link);
                e.set_handled(true);
            }
        }
    }
}

impl PdfPageVisual {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            document: RefCell::new(None),
            index: Cell::new(0),
            scene: RefCell::new(None),
            links: RefCell::new(None),
            owner: RefCell::new(None),
        }
    }

    /// Creates a visual without a page.
    pub fn new() -> Ref<Self> {
        instantiate(Self::construct())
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
        *self.scene.borrow_mut() = scene;
        *self.links.borrow_mut() = None;
        *self.document.borrow_mut() = document;
        self.invalidate_visual();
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
}
