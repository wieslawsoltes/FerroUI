//! A slide as visuals of the compositor: one for what is behind the shapes, and one for every few
//! shapes. A visual is recorded again only when one of its shapes looks different, so a change of
//! one shape costs the same on a slide with five shapes and on one with five hundred. The zoom is a
//! transform of the compositor and records nothing.

use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::imaging::BitmapInterpolationMode;
use ferroui_base::media::immutable::ImmutableTransform;
use ferroui_base::media::{DrawingContext, ITransform, RenderOptions};
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Matrix, Rect, Ref, RelativePoint, Size,
    StyledElementImpl, Visual, VisualImpl,
};
use ferroui_controls::{Control, ControlImpl, Panel, PanelImpl};
use ferroui_controls_office::SceneTarget;
use ferroui_drawingml::drawing::Scene;
use ferroui_presentation::render::{LaidShape, LaidSheet, SlideRenderer};
use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

/// How many shapes one visual has at most.
pub(crate) const CHUNK: usize = 12;

#[derive(Clone)]
pub(crate) enum Content {
    Nothing,
    /// The background and the shapes of the master and the layout.
    Behind(Rc<LaidSheet>),
    Shapes(Rc<LaidSheet>, Range<usize>),
    /// What was drawn elsewhere, such as a shape in the middle of an animation.
    Scene(Rc<Scene>),
}

/// Some of the shapes of a slide.
#[repr(C)]
pub struct SlideLayer {
    base: Control,
    renderer: RefCell<Option<Rc<SlideRenderer>>>,
    content: RefCell<Content>,
    /// Whether empty placeholders are left out.
    is_final: Cell<bool>,
}

ferro_class!(SlideLayer: Control);
ferroui_base::ferro_class_info!(SlideLayer { new: SlideLayer::new });
ferro_impl_classes!(SlideLayer: StyledElementImpl, InteractiveImpl, ControlImpl, LayoutableImpl, FerroObjectImpl);
ferro_impl_classes!(SlideLayer: InputElementImpl);

impl VisualImpl for SlideLayer {
    fn render(this: &Self, context: &mut DrawingContext) {
        let Some(renderer) = this.renderer.borrow().clone() else { return };
        let mut target = SceneTarget::new(context);
        match this.content.borrow().clone() {
            Content::Nothing => {}
            Content::Behind(sheet) => renderer.draw_behind(&sheet, &mut target),
            Content::Scene(scene) => scene.draw(&mut target),
            Content::Shapes(sheet, range) => {
                for index in range {
                    if !this.is_final.get() || !sheet.shapes[index].is_left_out {
                        renderer.draw_shapes(&sheet, index..index + 1, &mut target);
                    }
                }
            }
        }
    }
}

impl SlideLayer {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            renderer: RefCell::default(),
            content: RefCell::new(Content::Nothing),
            is_final: Cell::new(false),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.set_is_hit_test_visible(false);
        // Pictures are mostly shown much smaller than they are.
        RenderOptions::set_bitmap_interpolation_mode::<Visual>(&this, BitmapInterpolationMode::MediumQuality);
        this
    }

    /// A layer that leaves out the placeholders that are empty.
    pub(crate) fn of_show() -> Ref<Self> {
        let this = Self::new();
        this.is_final.set(true);
        this.set_render_transform_origin(RelativePoint::TOP_LEFT);
        this
    }

    pub(crate) fn set(&self, renderer: &Rc<SlideRenderer>, content: Content, is_same: bool) {
        *self.renderer.borrow_mut() = Some(Rc::clone(renderer));
        *self.content.borrow_mut() = content;
        if !is_same {
            self.invalidate_visual();
        }
    }
}

struct Chunk {
    layer: Ref<SlideLayer>,
    range: Range<usize>,
}

/// A slide at a scale. It draws only and does not take part in hit tests.
#[repr(C)]
pub struct SlideSurface {
    base: Panel,
    behind: Ref<SlideLayer>,
    chunks: RefCell<Vec<Chunk>>,
    sheet: RefCell<Option<Rc<LaidSheet>>>,
    scale: Cell<(f64, f64)>,
    is_final: Cell<bool>,
    /// How many layers were recorded again, for the tests.
    recorded: Cell<usize>,
}

ferro_class!(SlideSurface: Panel);
ferroui_base::ferro_class_info!(SlideSurface { new: SlideSurface::new });
ferro_impl_classes!(SlideSurface: StyledElementImpl, InteractiveImpl, ControlImpl, FerroObjectImpl, PanelImpl);
ferro_impl_classes!(SlideSurface: InputElementImpl, VisualImpl);

impl LayoutableImpl for SlideSurface {
    fn measure_override(this: &Self, _available: Size) -> Size {
        let size = this.sheet_size();
        for index in 0..this.children().count() {
            this.children().get(index).measure(size);
        }
        size
    }

    fn arrange_override(this: &Self, _final: Size) -> Size {
        let size = this.sheet_size();
        for index in 0..this.children().count() {
            this.children().get(index).arrange(Rect::from_size(size));
        }
        size
    }
}

impl SlideSurface {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Panel::construct(),
            behind: SlideLayer::new(),
            chunks: RefCell::default(),
            sheet: RefCell::default(),
            scale: Cell::new((1.0, 1.0)),
            is_final: Cell::new(false),
            recorded: Cell::new(0),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.set_is_hit_test_visible(false);
        this.set_render_transform_origin(RelativePoint::TOP_LEFT);
        this.children().add(this.behind.clone());
        this
    }

    /// Leaves out the placeholders that are empty, as a show does.
    pub fn set_final(&self, is_final: bool) {
        self.is_final.set(is_final);
    }

    pub fn sheet(&self) -> Option<Rc<LaidSheet>> {
        self.sheet.borrow().clone()
    }

    fn sheet_size(&self) -> Size {
        self.sheet.borrow().as_ref().map_or(Size::default(), |sheet| sheet.size)
    }

    /// How often a layer was recorded since the control was made.
    pub fn recorded(&self) -> usize {
        self.recorded.get()
    }

    /// Shows the slide larger or smaller.
    pub fn set_scale(&self, scale: f64) {
        self.set_scales((scale, scale));
    }

    /// Shows the slide at a scale for its width and one for its height, so that it fills whole pixels.
    pub(crate) fn set_scales(&self, scales: (f64, f64)) {
        if self.scale.replace(scales) != scales {
            let matrix = Matrix::create_scale(scales.0, scales.1);
            let transform: Rc<dyn ITransform> = Rc::new(ImmutableTransform::new(matrix));
            self.set_render_transform(Some(transform));
        }
    }

    pub fn scale(&self) -> f64 {
        self.scale.get().0
    }

    /// Shows a slide, and records only what is different in it.
    pub fn set_sheet(&self, renderer: &Rc<SlideRenderer>, sheet: Option<&Rc<LaidSheet>>) {
        let old = self.sheet.replace(sheet.cloned());
        let Some(sheet) = sheet else {
            self.behind.set(renderer, Content::Nothing, old.is_none());
            self.set_chunks(renderer, None, &[], 0);
            return;
        };
        if old.as_ref().is_some_and(|old| Rc::ptr_eq(old, sheet)) {
            return;
        }
        if old.as_ref().is_none_or(|old| old.size != sheet.size) {
            self.invalidate_measure();
        }
        let is_same = old.as_ref().is_some_and(|old| old.has_same_behind(sheet));
        self.recorded.set(self.recorded.get() + usize::from(!is_same));
        self.behind.set(renderer, Content::Behind(Rc::clone(sheet)), is_same);
        let shapes: &[Rc<LaidShape>] = old.as_ref().map_or(&[], |old| &old.shapes);
        let shapes = if old.as_ref().is_some_and(|old| !old.has_same_slide_image(sheet)) { &[] } else { shapes };
        self.set_chunks(renderer, Some(sheet), shapes, old.as_ref().map_or(0, |old| old.shapes.len()));
    }

    fn set_chunks(
        &self,
        renderer: &Rc<SlideRenderer>,
        sheet: Option<&Rc<LaidSheet>>,
        old: &[Rc<LaidShape>],
        old_count: usize,
    ) {
        let new: &[Rc<LaidShape>] = sheet.map_or(&[], |sheet| &sheet.shapes);
        let is_same = |(one, two): &(&Rc<LaidShape>, &Rc<LaidShape>)| Rc::ptr_eq(one, two);
        let front = old.iter().zip(new).take_while(is_same).count();
        let rest = old.len().min(new.len()) - front;
        let back = old.iter().rev().zip(new.iter().rev()).take(rest).take_while(is_same).count();
        // Where a shape of the slide before is now, when it is in the part that is the same.
        let moved = |index: usize| if index <= front { index } else { (index + new.len()).saturating_sub(old_count) };

        let mut ranges: Vec<(Range<usize>, Option<usize>)> = Vec::new();
        {
            let chunks = self.chunks.borrow();
            let mut next = 0;
            for (index, chunk) in chunks.iter().enumerate() {
                let is_front = chunk.range.end <= front;
                let is_back = chunk.range.start >= old_count - back && !old.is_empty();
                // A change of a shape in place keeps the chunks as they are.
                let is_in_place = old.len() == new.len();
                let start =
                    if is_front || is_in_place { chunk.range.start } else { moved(chunk.range.start).max(next) };
                let end = if is_front || is_in_place { chunk.range.end } else { moved(chunk.range.end).max(start) };
                let end = end.min(new.len());
                if !(is_front || is_back || is_in_place) {
                    // Shapes came or went in the chunk. It goes on until the next one that is kept.
                    let end = if index + 1 == chunks.len() { new.len() } else { end };
                    if end > next {
                        ranges.push((next..end, Some(index)));
                        next = end;
                    }
                    continue;
                }
                if start > next {
                    ranges.push((next..start, None));
                }
                if end > start {
                    ranges.push((start..end, Some(index)));
                }
                next = end.max(next);
            }
            if next < new.len() {
                ranges.push((next..new.len(), None));
            }
        }
        // Chunks that grew too large are divided.
        let ranges = ranges.into_iter().flat_map(|(range, chunk)| {
            let parts = range.len().div_ceil(CHUNK).max(1);
            let parts = if range.len() > 2 * CHUNK || chunk.is_none() { parts } else { 1 };
            let length = range.len().div_ceil(parts);
            (0..parts).map(move |part| {
                let start = range.start + part * length;
                (start..(start + length).min(range.end), chunk.filter(|_| part == 0))
            })
        });

        let mut old_chunks: Vec<Option<Chunk>> = self.chunks.take().into_iter().map(Some).collect();
        let mut chunks = Vec::new();
        for (range, known) in ranges {
            let known = known.and_then(|index| old_chunks[index].take());
            let is_same = known.as_ref().is_some_and(|chunk| {
                chunk.range.len() == range.len()
                    && chunk.range.end <= old.len()
                    && old[chunk.range.clone()].iter().zip(&new[range.clone()]).all(|(one, two)| Rc::ptr_eq(one, two))
            });
            let layer = known.map(|chunk| chunk.layer);
            let layer = layer.unwrap_or_else(SlideLayer::new);
            layer.is_final.set(self.is_final.get());
            if let Some(sheet) = sheet {
                layer.set(renderer, Content::Shapes(Rc::clone(sheet), range.clone()), is_same);
            }
            self.recorded.set(self.recorded.get() + usize::from(!is_same));
            chunks.push(Chunk { layer, range });
        }
        // The children, in the order of the shapes.
        let children = self.children();
        for chunk in old_chunks.into_iter().flatten() {
            children.remove(chunk.layer.clone());
        }
        for (index, chunk) in chunks.iter().enumerate() {
            let child: Ref<Control> = chunk.layer.clone().upcast();
            let place = index + 1;
            if place >= children.count() || !Ref::ptr_eq(&children.get(place), &child) {
                children.remove(child.clone());
                children.insert(place, child);
            }
        }
        *self.chunks.borrow_mut() = chunks;
    }
}
