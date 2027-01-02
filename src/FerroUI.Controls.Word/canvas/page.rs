//! A page as visuals of the compositor: what is on it, and the selection over that. The page is
//! recorded again only when it was made again, and the selection only when it is another one on
//! this page. Scrolling records nothing.

use super::overlay::{brush, pen};
use crate::session::WordSession;
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::immutable::ImmutableTransform;
use ferroui_base::media::{DrawingContext, Geometry, ITransform, StreamGeometry};
use ferroui_base::platform::IGeometryContext;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Matrix, Point, Rect, Ref,
    RelativePoint, Size, StyledElementImpl, VisualImpl,
};
use ferroui_controls::{Control, ControlImpl, Panel, PanelImpl};
use ferroui_controls_office::SceneTarget;
use ferroui_word_layout::{PaintOptions, Patch};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The paper with everything on it.
#[repr(C)]
pub struct PageLayer {
    base: Control,
    session: RefCell<Option<Rc<WordSession>>>,
    page: Cell<usize>,
    /// The number of the page as it was recorded; nothing for a page that is not made yet.
    stamp: Cell<Option<u64>>,
    options: Cell<PaintOptions>,
    /// The page is a sheet of paper, and not a part of a larger ground.
    has_edges: Cell<bool>,
    recorded: Cell<usize>,
}

ferro_class!(PageLayer: Control);
ferroui_base::ferro_class_info!(PageLayer {
    new: PageLayer::new
});
ferro_impl_classes!(PageLayer: StyledElementImpl, InteractiveImpl, ControlImpl, LayoutableImpl);
ferro_impl_classes!(PageLayer: InputElementImpl, FerroObjectImpl);

impl VisualImpl for PageLayer {
    fn render(this: &Self, context: &mut DrawingContext) {
        this.recorded.set(this.recorded.get() + 1);
        let paper = Rect::from_size(this.bounds().size());
        // The edge is as thin as a line of the screen can be.
        let line = 1.0 / this.options.get().scale.max(0.1);
        let edge = paper.inflate(line / 2.0);
        if this.has_edges.get() {
            context.draw_rectangle(
                None,
                Some(&pen(0x5080_8080, line)),
                edge,
                0.0,
                0.0,
                &Default::default(),
            );
            context.draw_rectangle(
                Some(&brush(0xFFFF_FFFF)),
                None,
                paper,
                0.0,
                0.0,
                &Default::default(),
            );
        }
        let (Some(session), Some(_)) = (this.session.borrow().clone(), this.stamp.get()) else {
            return;
        };
        let options = this.options.get();
        let scene =
            session.layout(|layout, painter| layout.paint(this.page.get(), painter, options));
        if let Some(scene) = scene {
            scene.draw(&mut SceneTarget::new(context));
        }
    }
}

impl PageLayer {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            session: RefCell::default(),
            page: Cell::new(0),
            stamp: Cell::new(None),
            options: Cell::new(PaintOptions {
                background: true,
                ..PaintOptions::default()
            }),
            has_edges: Cell::new(true),
            recorded: Cell::new(0),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.set_is_hit_test_visible(false);
        this.set_clip_to_bounds(false);
        this
    }
}

/// Parts of a page in one color, such as the selected text.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Marks {
    pub color: u32,
    pub patches: Vec<Patch>,
}

/// Text on a page with a wavy line under it: its box, and the height of its baseline.
pub(super) type Wave = (Patch, f64);

/// The color of the lines under wrong words.
const WRONG: u32 = 0xFFE8_1123;

/// The selection and other marks over a page.
#[repr(C)]
pub struct MarkLayer {
    base: Control,
    marks: RefCell<Vec<Marks>>,
    waves: RefCell<Vec<Wave>>,
    scale: Cell<f64>,
    recorded: Cell<usize>,
}

ferro_class!(MarkLayer: Control);
ferroui_base::ferro_class_info!(MarkLayer {
    new: MarkLayer::new
});
ferro_impl_classes!(MarkLayer: StyledElementImpl, InteractiveImpl, ControlImpl, LayoutableImpl);
ferro_impl_classes!(MarkLayer: InputElementImpl, FerroObjectImpl);

impl VisualImpl for MarkLayer {
    fn render(this: &Self, context: &mut DrawingContext) {
        this.recorded.set(this.recorded.get() + 1);
        let scale = this.scale.get();
        let whole = |value: f64| (value * scale).round() / scale;
        for marks in this.marks.borrow().iter() {
            let brush = brush(marks.color);
            for patch in &marks.patches {
                let matrix = patch.matrix;
                let is_upright = matrix.m12 == 0.0 && matrix.m21 == 0.0;
                if is_upright {
                    // Parts beside each other share an edge on whole pixels, so no line is seen
                    // between them.
                    let bounds = patch.bounds();
                    let (left, top) = (whole(bounds.x), whole(bounds.y));
                    let (right, bottom) = (whole(bounds.right()), whole(bounds.bottom()));
                    let rect =
                        Rect::new(left, top, (right - left).max(0.0), (bottom - top).max(0.0));
                    context.draw_rectangle(Some(&brush), None, rect, 0.0, 0.0, &Default::default());
                } else {
                    let state = context.push_transform(matrix);
                    context.draw_rectangle(
                        Some(&brush),
                        None,
                        patch.rect,
                        0.0,
                        0.0,
                        &Default::default(),
                    );
                    context.pop(state);
                }
            }
        }
        if let Some(waves) = waves(&this.waves.borrow()) {
            context.draw_geometry(None, Some(&pen(WRONG, 1.0)), &waves);
        }
    }
}

/// The lines under some texts as one geometry, so that they are drawn at once.
fn waves(texts: &[Wave]) -> Option<Ref<Geometry>> {
    const RISE: f64 = 1.0;
    const STEP: f64 = 2.0;
    if texts.is_empty() {
        return None;
    }
    let geometry = StreamGeometry::new();
    let mut lines = geometry.open();
    for (patch, baseline) in texts {
        let (rect, matrix) = (patch.rect, patch.matrix);
        // Under the letters, but not in the next line.
        let y = (baseline + 2.5).min(rect.bottom() - RISE);
        let mut x = rect.x;
        let mut is_up = true;
        lines.begin_figure(matrix.transform(Point::new(x, y)), false);
        while x < rect.right() {
            x = (x + STEP).min(rect.right());
            let to = Point::new(x, if is_up { y - RISE } else { y + RISE });
            lines.line_to(matrix.transform(to), true);
            is_up = !is_up;
        }
        lines.end_figure(false);
    }
    drop(lines);
    Some(geometry.upcast())
}

impl MarkLayer {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            marks: RefCell::default(),
            waves: RefCell::default(),
            scale: Cell::new(1.0),
            recorded: Cell::new(0),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.set_is_hit_test_visible(false);
        this
    }
}

/// A page of a document at a scale. It draws only and takes no part in hit tests.
#[repr(C)]
pub struct PageView {
    base: Panel,
    layer: Ref<PageLayer>,
    marks: Ref<MarkLayer>,
    page: Cell<usize>,
    size: Cell<Size>,
    scale: Cell<f64>,
}

ferro_class!(PageView: Panel);
ferroui_base::ferro_class_info!(PageView {
    new: PageView::new,
    markup: { namespace: "FerroUI.Controls" },
});
ferro_impl_classes!(PageView: StyledElementImpl, InteractiveImpl, ControlImpl, PanelImpl);
ferro_impl_classes!(PageView: InputElementImpl, VisualImpl, FerroObjectImpl);

impl LayoutableImpl for PageView {
    fn measure_override(this: &Self, _available: Size) -> Size {
        let size = this.size.get();
        this.layer.measure(size);
        this.marks.measure(size);
        size
    }

    fn arrange_override(this: &Self, _final: Size) -> Size {
        let size = this.size.get();
        this.layer.arrange(Rect::from_size(size));
        this.marks.arrange(Rect::from_size(size));
        size
    }
}

impl PageView {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Panel::construct(),
            layer: PageLayer::new(),
            marks: MarkLayer::new(),
            page: Cell::new(0),
            size: Cell::default(),
            scale: Cell::new(1.0),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.set_is_hit_test_visible(false);
        this.set_clip_to_bounds(false);
        this.set_use_layout_rounding(false);
        this.set_render_transform_origin(RelativePoint::TOP_LEFT);
        this.children().add(this.layer.clone());
        this.children().add(this.marks.clone());
        this
    }

    /// The index of the page that is shown.
    pub fn page(&self) -> usize {
        self.page.get()
    }

    /// How often the page and its marks were recorded.
    pub fn recorded(&self) -> (usize, usize) {
        (self.layer.recorded.get(), self.marks.recorded.get())
    }

    /// Shows the page larger or smaller. The text stays as it was recorded.
    pub fn set_scale(&self, scale: f64) {
        if self.scale.replace(scale) != scale {
            let transform: Rc<dyn ITransform> =
                Rc::new(ImmutableTransform::new(Matrix::create_scale(scale, scale)));
            self.set_render_transform(Some(transform));
        }
    }

    /// Shows a page of a session, and records it only when it looks different. Without edges it is
    /// seen as a part of what is around it.
    pub fn show(
        &self,
        session: &Rc<WordSession>,
        page: usize,
        options: PaintOptions,
        has_edges: bool,
    ) {
        let (stamp, size) =
            session.layout(|layout, _| (layout.page_stamp(page), layout.page_size(page)));
        let size = Size::new(size.0, size.1);
        self.page.set(page);
        if self.size.replace(size) != size {
            self.invalidate_measure();
        }
        let layer = &self.layer;
        let is_other = layer
            .session
            .borrow()
            .as_ref()
            .is_none_or(|known| !Rc::ptr_eq(known, session));
        if is_other {
            *layer.session.borrow_mut() = Some(Rc::clone(session));
        }
        layer.page.set(page);
        let is_same = layer.stamp.replace(stamp) == stamp
            && layer.options.replace(options) == options
            && layer.has_edges.replace(has_edges) == has_edges;
        if is_other || !is_same {
            layer.options.set(options);
            layer.has_edges.set(has_edges);
            layer.invalidate_visual();
        }
        if self.marks.scale.replace(options.scale.max(0.01)) != options.scale.max(0.01) {
            self.marks.invalidate_visual();
        }
    }

    pub(super) fn set_marks(&self, marks: Vec<Marks>, waves: Vec<Wave>) {
        if *self.marks.marks.borrow() != marks || *self.marks.waves.borrow() != waves {
            *self.marks.marks.borrow_mut() = marks;
            *self.marks.waves.borrow_mut() = waves;
            self.marks.invalidate_visual();
        }
    }
}
