//! `PrintPageRoot`: the off-screen root a page is laid out in, never attached to a window.
//!
//! A page is a FerroUI control tree measured and arranged at the printable size of the page. The
//! root is the logical and visual root of that tree, with its own layout manager and a
//! presentation source that renders nothing (the page is drawn by the page renderer, #1883). Its
//! styling parent is the application's global styles, so the controls of a page get the
//! application's styles, control themes and resources, as on screen.

use ferroui_base::input::{FocusManager, IInputRoot, InputElement, InputElementImpl};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{ILayoutManager, ILayoutRoot, LayoutManager, Layoutable, LayoutableImpl, LayoutableImplExt};
use ferroui_base::reactive::{Disposable, IDisposable};
use ferroui_base::rendering::composition::{LocalFuture, RenderInterfaceFeature};
use ferroui_base::rendering::{IHitTester, IPresentationSource, IRenderer, ManagedHitTester, RendererDiagnostics, SceneInvalidatedEventArgs};
use ferroui_base::styling::{IGlobalStyles, IStyleHost, StyleHostRef, ThemeVariant};
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroLocator, FerroObjectImpl, FerroObjectImplExt, IntoRef,
    LocatorExtensions, PixelPoint, Point, Rect, Ref, Size, StyledElementImpl, Visual, VisualImpl, WeakRef,
};
use ferroui_controls::{Control, ControlImpl, Decorator};
use std::any::TypeId;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// The renderer of a page root: it renders nothing. A page is drawn by the page renderer, which
/// walks the tree itself.
struct PageRenderer;

impl IRenderer for PageRenderer {
    fn diagnostics(&self) -> Rc<RendererDiagnostics> {
        RendererDiagnostics::new()
    }

    fn scene_invalidated(&self, _handler: Rc<dyn Fn(&SceneInvalidatedEventArgs)>) -> Rc<dyn IDisposable> {
        Disposable::empty()
    }

    fn try_get_render_interface_feature(&self, _feature_type: TypeId) -> LocalFuture<Option<RenderInterfaceFeature>> {
        Box::pin(std::future::ready(None))
    }

    fn add_dirty(&self, _visual: &Visual) {}
    fn recalculate_children(&self, _visual: &Visual) {}
    fn resized(&self, _size: Size) {}
    fn paint(&self, _rect: Rect) {}
    fn start(&self) {}
    fn stop(&self) {}
    fn dispose(&self) {}
}

/// The presentation source and layout root of a [`PrintPageRoot`].
struct PageSource {
    this: Weak<PageSource>,
    root: WeakRef<PrintPageRoot>,
    focus_manager: Rc<FocusManager>,
    layout_manager: RefCell<Option<Rc<dyn ILayoutManager>>>,
}

impl PageSource {
    fn new(root: WeakRef<PrintPageRoot>) -> Rc<Self> {
        let source = Rc::new_cyclic(|this: &Weak<PageSource>| PageSource {
            this: this.clone(),
            root,
            focus_manager: FocusManager::new(),
            layout_manager: RefCell::new(None),
        });
        let as_layout_root: Rc<dyn ILayoutRoot> = source.clone();
        let layout_manager: Rc<dyn ILayoutManager> = LayoutManager::new(Rc::downgrade(&as_layout_root));
        *source.layout_manager.borrow_mut() = Some(layout_manager);
        source
    }

    fn root(&self) -> Ref<PrintPageRoot> {
        self.root.upgrade().expect("the page root of a page source is alive")
    }
}

impl IPresentationSource for PageSource {
    fn root_visual(&self) -> Option<Ref<Visual>> {
        self.root.upgrade().map(Ref::upcast)
    }

    fn render_scaling(&self) -> f64 {
        1.0
    }

    fn renderer(&self) -> Rc<dyn IRenderer> {
        Rc::new(PageRenderer)
    }

    fn layout_root(&self) -> Rc<dyn ILayoutRoot> {
        self.this.upgrade().expect("a page source is alive while it is used")
    }

    fn client_size(&self) -> Size {
        self.root.upgrade().map_or(Size::new(0.0, 0.0), |root| root.page_size())
    }

    fn hit_tester(&self) -> Rc<dyn IHitTester> {
        Rc::new(ManagedHitTester::new())
    }

    fn input_root(&self) -> Rc<dyn IInputRoot> {
        self.this.upgrade().expect("a page source is alive while it is used")
    }

    fn point_to_screen(&self, point: Point) -> Option<PixelPoint> {
        Some(PixelPoint::from_point(point, 1.0))
    }

    fn point_to_client(&self, point: PixelPoint) -> Option<Point> {
        Some(point.to_point(1.0))
    }
}

/// A page takes no input: the input root has nothing under a pointer.
impl IInputRoot for PageSource {
    fn focus_manager(&self) -> Option<Rc<FocusManager>> {
        Some(self.focus_manager.clone())
    }

    fn pointer_over_element(&self) -> Option<Ref<InputElement>> {
        None
    }

    fn set_pointer_over_element(&self, _value: Option<Ref<InputElement>>) {}

    fn cursor_element(&self) -> Option<Ref<InputElement>> {
        None
    }

    fn set_cursor_element(&self, _value: Option<Ref<InputElement>>) {}

    fn root_element(&self) -> Ref<InputElement> {
        self.root().upcast()
    }

    fn focus_root(&self) -> Ref<InputElement> {
        self.root().upcast()
    }

    fn pointer_over_invalidated(&self) {}
}

impl ILayoutRoot for PageSource {
    fn layout_scaling(&self) -> f64 {
        1.0
    }

    fn layout_manager(&self) -> Rc<dyn ILayoutManager> {
        self.layout_manager.borrow().clone().expect("a page source has a layout manager")
    }

    fn root_visual(&self) -> Ref<Layoutable> {
        self.root().upcast()
    }
}

/// The off-screen root of one page: a decorator whose child is the content of the page, laid
/// out at [`page_size`](Self::page_size) with [`update_layout`](Self::update_layout).
///
/// The content gets the application's styles and resources; the theme variant is the light one
/// by default (pages are printed on white paper), [`set_theme_variant`](Self::set_theme_variant)
/// changes it.
#[repr(C)]
pub struct PrintPageRoot {
    base: Decorator,
    page_size: Cell<Size>,
    size_to_content: Cell<bool>,
    source: RefCell<Option<Rc<PageSource>>>,
    global_styles: RefCell<Option<Rc<dyn IGlobalStyles>>>,
}

ferro_class!(PrintPageRoot: Decorator);
ferro_impl_classes!(PrintPageRoot: VisualImpl, InteractiveImpl, InputElementImpl, ControlImpl);

#[ferroui_base::ferro_override]
impl FerroObjectImpl for PrintPageRoot {
    fn constructed(this: &Self) {
        Self::parent_constructed(this);
        *this.global_styles.borrow_mut() = FerroLocator::current().get_service::<dyn IGlobalStyles>();
        this.styling_parent_changed();
        let source = PageSource::new(this.to_ref().downgrade());
        *this.source.borrow_mut() = Some(source.clone());
        source.focus_manager.set_content_root(Some(this.to_ref().upcast()));
        this.set_is_visible(true);
        this.set_value(ThemeVariant::requested_theme_variant_property(), Some(ThemeVariant::light()));
        this.set_presentation_source_for_root_visual(Some(source));
    }
}

/// A layout pass queued on the dispatcher must not outlive the root: the layout manager is
/// disposed with it.
impl Drop for PrintPageRoot {
    fn drop(&mut self) {
        if let Some(source) = self.source.borrow().as_ref() {
            source.layout_manager().dispose();
        }
    }
}

ferroui_base::ferro_overrides! { impl StyledElementImpl for PrintPageRoot {
    fn is_logical_root(_this: &Self) -> bool {
        true
    }

    fn styling_parent(this: &Self) -> Option<StyleHostRef> {
        let global_styles = this.global_styles.borrow().clone()?;
        let host: Rc<dyn IStyleHost> = global_styles;
        Some(StyleHostRef::Other(host))
    }

    fn is_theme_variant_root(_this: &Self) -> bool {
        true
    }
} }

#[ferroui_base::ferro_override]
impl LayoutableImpl for PrintPageRoot {
    fn measure_override(this: &Self, _available_size: Size) -> Size {
        let size = this.page_size.get();
        let measured = Self::parent_measure_override(this, size);
        if this.size_to_content.get() {
            measured
        } else {
            size
        }
    }
}

impl PrintPageRoot {
    /// Field initialisation, for classes that derive from the page root.
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Decorator::construct(),
            page_size: Cell::new(Size::new(0.0, 0.0)),
            size_to_content: Cell::new(false),
            source: RefCell::new(None),
            global_styles: RefCell::new(None),
        }
    }

    /// An empty root.
    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// A root with `content`, laid out at `size`.
    ///
    /// Content that is the child of another page root is moved to this one.
    pub fn with_content(content: impl IntoRef<Control>, size: Size) -> Ref<Self> {
        let content = content.into_ref();
        Self::detach_from_page_root(&content);
        let root = Self::new();
        root.set_page_size(size);
        root.set_child(content);
        root.update_layout();
        root
    }

    /// The page root `content` is the child of, if it is one.
    pub fn of(content: &Control) -> Option<Ref<PrintPageRoot>> {
        content.parent().and_then(|parent| parent.cast::<PrintPageRoot>())
    }

    /// Takes `content` out of the page root it is in, if any, so that another root can host it.
    pub(crate) fn detach_from_page_root(content: &Control) {
        if let Some(root) = Self::of(content) {
            root.set_child(None::<Ref<Control>>);
        }
    }

    /// The size the content is laid out at, in DIPs.
    pub fn page_size(&self) -> Size {
        self.page_size.get()
    }

    /// Sets the size the content is laid out at; [`update_layout`](Self::update_layout) lays it
    /// out again.
    pub fn set_page_size(&self, size: Size) {
        if self.page_size.get() != size {
            self.page_size.set(size);
            self.invalidate_measure();
        }
    }

    /// Whether the root takes the size of its content (measured with the page size as the space
    /// available) rather than the page size: for a visual printed at its own size.
    pub fn size_to_content(&self) -> bool {
        self.size_to_content.get()
    }

    pub fn set_size_to_content(&self, value: bool) {
        if self.size_to_content.get() != value {
            self.size_to_content.set(value);
            self.invalidate_measure();
        }
    }

    /// Sets the theme variant of the page (the light one by default); `None` follows the
    /// application.
    pub fn set_theme_variant(&self, variant: Option<ThemeVariant>) {
        self.set_value(ThemeVariant::requested_theme_variant_property(), variant);
    }

    /// The layout manager of the root.
    pub fn layout_manager(&self) -> Rc<dyn ILayoutManager> {
        self.source.borrow().as_ref().expect("a page root has a page source").layout_manager()
    }

    /// Lays the content out at the page size: measures, arranges and runs the layout passes
    /// that template application and bindings ask for, until the layout settles.
    pub fn update_layout(&self) {
        self.layout_manager().execute_initial_layout_pass();
    }

    /// The bounds of the laid-out root, in DIPs.
    pub fn layout_size(&self) -> Size {
        self.bounds().size()
    }
}

/// The page root of `content` laid out at `size`: `content` itself, moved from the page root it
/// may be in; or, for a control shown elsewhere (a control has one parent), a presenter that
/// draws it as it is laid out there.
pub(crate) fn host_page_content(content: Ref<Control>, size: Size) -> Ref<PrintPageRoot> {
    let shown_elsewhere = content.parent().is_some() && PrintPageRoot::of(&content).is_none();
    if shown_elsewhere {
        let bounds = Rect::from_size(content.bounds().size());
        let presenter = crate::print_visual::PrintVisualPresenter::new(content.upcast(), bounds, 1.0);
        PrintPageRoot::with_content(presenter, size)
    } else {
        PrintPageRoot::with_content(content, size)
    }
}
