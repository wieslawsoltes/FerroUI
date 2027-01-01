//! `PrintVisual`: one visual printed on one page, scaled to fit, or tiled across pages (WPF's
//! `PrintDialog.PrintVisual`).

use crate::document_paginator::{DocumentPage, DocumentPaginator};
use crate::page_root::PrintPageRoot;
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::DrawingContext;
use ferroui_base::rendering::ImmediateRenderer;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Matrix, Rect, Ref, Size, StyledElementImpl, Visual,
    VisualImpl,
};
use ferroui_controls::{Control, ControlImpl};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// How [`PrintVisual`] puts its visual on pages.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum PrintVisualMode {
    /// One page; the visual is scaled to fill the page, keeping its aspect ratio.
    #[default]
    ScaleToFit,
    /// One page; a visual larger than the page is shrunk to fit it, a smaller one keeps its size.
    ShrinkToFit,
    /// One page at the visual's size; what does not fit is cut off (WPF's `PrintVisual`).
    ActualSize,
    /// As many pages as the visual needs at `scale` (1 is its size), left to right and top to
    /// bottom.
    Tile {
        /// The scale of the visual.
        scale: f64,
    },
}

/// Draws a part of another visual, scaled: the content of a page of a [`PrintVisual`].
///
/// The visual is drawn where it is, as it is laid out (on screen or off it), with the immediate
/// renderer; it is not moved into the page.
#[repr(C)]
pub struct PrintVisualPresenter {
    base: Control,
    source: RefCell<Option<Ref<Visual>>>,
    source_rect: Cell<Rect>,
    scale: Cell<f64>,
}

ferro_class!(PrintVisualPresenter: Control);
ferro_impl_classes!(
    PrintVisualPresenter: FerroObjectImpl,
    StyledElementImpl,
    LayoutableImpl,
    InteractiveImpl,
    InputElementImpl,
    ControlImpl
);

#[ferroui_base::ferro_override]
impl VisualImpl for PrintVisualPresenter {
    fn render(this: &Self, context: &mut DrawingContext) {
        let Some(source) = this.source.borrow().clone() else { return };
        let scale = this.scale.get();
        let state = context.push_transform(Matrix::create_scale(scale, scale));
        ImmediateRenderer::render_clipped(context, &source, this.source_rect.get());
        context.pop(state);
    }
}

impl PrintVisualPresenter {
    /// Field initialisation, for classes that derive from the presenter.
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            source: RefCell::new(None),
            source_rect: Cell::new(Rect::default()),
            scale: Cell::new(1.0),
        }
    }

    /// A presenter of the part `source_rect` (in the coordinates of `source`) of `source`, at
    /// `scale`.
    pub fn new(source: Ref<Visual>, source_rect: Rect, scale: f64) -> Ref<Self> {
        let this = instantiate!(Self::construct());
        *this.source.borrow_mut() = Some(source);
        this.source_rect.set(source_rect);
        this.scale.set(scale);
        this.set_clip_to_bounds(true);
        this
    }

    /// The part of the visual drawn, in its coordinates.
    pub fn source_rect(&self) -> Rect {
        self.source_rect.get()
    }

    /// The scale it is drawn at.
    pub fn scale(&self) -> f64 {
        self.scale.get()
    }
}

/// The layout of a visual on pages: its size, its scale and the grid of pages.
#[derive(Clone, Copy, Debug, PartialEq)]
struct VisualLayout {
    size: Size,
    scale: f64,
    columns: usize,
    rows: usize,
}

/// Prints one visual (WPF's `PrintDialog.PrintVisual`): on one page, scaled to fit, shrunk to fit
/// or at its size, or tiled across pages at a scale ([`PrintVisualMode`]).
///
/// The visual is printed as it is laid out: a visual shown in a window as it is on screen. A
/// control that is in no tree is laid out at its own size, off screen, first.
pub struct PrintVisual {
    visual: Ref<Visual>,
    mode: PrintVisualMode,
    page_size: Cell<Size>,
    host: RefCell<Option<Ref<PrintPageRoot>>>,
    layout: Cell<Option<VisualLayout>>,
    pages: RefCell<Vec<Option<Ref<PrintPageRoot>>>>,
}

impl PrintVisual {
    /// Prints `visual` scaled to fit one page.
    pub fn new(visual: Ref<Visual>) -> Rc<Self> {
        Self::with_mode(visual, PrintVisualMode::ScaleToFit)
    }

    /// Prints `visual` as `mode` says.
    pub fn with_mode(visual: Ref<Visual>, mode: PrintVisualMode) -> Rc<Self> {
        Rc::new(Self {
            visual,
            mode,
            page_size: Cell::new(Size::new(0.0, 0.0)),
            host: RefCell::new(None),
            layout: Cell::new(None),
            pages: RefCell::new(Vec::new()),
        })
    }

    /// The visual printed.
    pub fn visual(&self) -> &Ref<Visual> {
        &self.visual
    }

    /// How the visual is put on pages.
    pub fn mode(&self) -> PrintVisualMode {
        self.mode
    }

    /// The scale the visual is printed at, once laid out for a page size.
    pub fn scale(&self) -> Option<f64> {
        self.layout.get().map(|layout| layout.scale)
    }

    /// The columns and rows of pages, once laid out for a page size.
    pub fn page_grid(&self) -> Option<(usize, usize)> {
        self.layout.get().map(|layout| (layout.columns, layout.rows))
    }

    /// The size of the visual: a control in no tree is laid out at its own size first.
    fn visual_size(&self) -> Size {
        if self.visual.visual_parent().is_none() && self.host.borrow().is_none() {
            if let Some(control) = self.visual.cast::<Control>() {
                if !control.is::<PrintPageRoot>() {
                    let host = PrintPageRoot::new();
                    host.set_size_to_content(true);
                    host.set_page_size(Size::INFINITY);
                    host.set_child(control);
                    host.update_layout();
                    *self.host.borrow_mut() = Some(host);
                }
            }
        }
        self.visual.bounds().size()
    }

    fn compute_layout(&self) -> VisualLayout {
        if let Some(layout) = self.layout.get() {
            return layout;
        }
        let page = self.page_size.get();
        let size = self.visual_size();
        let fit = if size.width > 0.0 && size.height > 0.0 && page.width > 0.0 && page.height > 0.0 {
            (page.width / size.width).min(page.height / size.height)
        } else {
            1.0
        };
        let scale = match self.mode {
            PrintVisualMode::ScaleToFit => fit,
            PrintVisualMode::ShrinkToFit => fit.min(1.0),
            PrintVisualMode::ActualSize => 1.0,
            PrintVisualMode::Tile { scale } if scale.is_finite() && scale > 0.0 => scale,
            PrintVisualMode::Tile { .. } => 1.0,
        };
        let (columns, rows) = match self.mode {
            PrintVisualMode::Tile { .. } if page.width > 0.0 && page.height > 0.0 => {
                let count = |extent: f64, page: f64| ((extent * scale / page) - 1e-9).ceil().max(1.0) as usize;
                (count(size.width, page.width), count(size.height, page.height))
            }
            _ => (1, 1),
        };
        let layout = VisualLayout { size, scale, columns, rows };
        self.layout.set(Some(layout));
        *self.pages.borrow_mut() = vec![None; columns * rows];
        layout
    }

    /// The part of the visual on page `page_number` (0-based), in the coordinates of the visual.
    fn tile_rect(&self, layout: &VisualLayout, page_number: usize) -> Rect {
        let page = self.page_size.get();
        let width = page.width / layout.scale;
        let height = page.height / layout.scale;
        let column = page_number % layout.columns;
        let row = page_number / layout.columns;
        Rect::new(column as f64 * width, row as f64 * height, width, height)
    }
}

impl DocumentPaginator for PrintVisual {
    fn is_page_count_valid(&self) -> bool {
        self.layout.get().is_some()
    }

    fn page_count(&self) -> usize {
        self.compute_layout();
        self.pages.borrow().len()
    }

    fn page_size(&self) -> Size {
        self.page_size.get()
    }

    fn set_page_size(&self, size: Size) {
        if self.page_size.get() != size {
            self.page_size.set(size);
            self.layout.set(None);
            self.pages.borrow_mut().clear();
        }
    }

    fn get_page(&self, page_number: usize) -> Option<DocumentPage> {
        let layout = self.compute_layout();
        if page_number >= layout.columns * layout.rows {
            return None;
        }
        let size = self.page_size.get();
        let existing = self.pages.borrow().get(page_number).cloned().flatten();
        let root = match existing {
            Some(root) => root,
            None => {
                let presenter = PrintVisualPresenter::new(self.visual.clone(), self.tile_rect(&layout, page_number), layout.scale);
                let root = PrintPageRoot::with_content(presenter, size);
                self.pages.borrow_mut()[page_number] = Some(root.clone());
                root
            }
        };
        Some(DocumentPage::new(root.upcast(), size))
    }

    fn compute_page_count(&self) {
        self.compute_layout();
    }
}
