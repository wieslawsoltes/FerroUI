//! Composition brushes that the compositor paints itself (effect, backdrop,
//! surface, nine-grid and mask brushes, and the XAML brushes over them) as
//! the fill or the stroke of what render data draws: an element whose
//! background is such a brush (winui-materials.md).

use crate::media::immutable::{ImmutableDashStyle, ImmutablePen, ImmutableSolidColorBrush};
use crate::media::imaging::BitmapBlendingMode;
use crate::media::{BoxShadows, Colors, IBrush, IImmutableBrush, IPen, ITransform};
use crate::platform::{IDrawingContextImpl, IGeometryImpl, IGlyphRunImpl};
use crate::brushes::paint_composition_brush;
use crate::server::IServerObject;
use crate::{Point, Rect, RelativePoint, RoundedRect};
use std::any::Any;
use std::cell::Cell;
use std::rc::Rc;

crate::ferro_thread_local! {
    static BOUNDED_EFFECT_CONTEXT: Cell<Option<usize>> = const { Cell::new(None) };
}

pub(crate) fn is_bounded_effect_context(canvas: &dyn IDrawingContextImpl) -> bool {
    let identity = canvas as *const dyn IDrawingContextImpl as *const () as usize;
    BOUNDED_EFFECT_CONTEXT.with(|current| current.get() == Some(identity))
}

fn with_bounded_effect_context(canvas: &mut dyn IDrawingContextImpl, paint: impl FnOnce(&mut dyn IDrawingContextImpl)) {
    struct Restore(Option<usize>);
    impl Drop for Restore {
        fn drop(&mut self) { BOUNDED_EFFECT_CONTEXT.with(|current| current.set(self.0)); }
    }
    let identity = canvas as *mut dyn IDrawingContextImpl as *mut () as usize;
    let _restore = Restore(BOUNDED_EFFECT_CONTEXT.with(|current| current.replace(Some(identity))));
    paint(canvas);
}

/// The brush of the render thread that stands for a composition brush the
/// drawing contexts cannot draw: what `as_brush` of such a server brush
/// returns. The replay of render data fills and strokes with it by painting
/// the brush ([`paint_composition_brush`]) inside the shape; a drawing
/// context that is handed one directly draws nothing with it.
pub struct CompositionPaintedBrush {
    object: Rc<dyn IServerObject>,
}

/// What a painted brush fills or strokes.
#[derive(Clone, Copy)]
pub enum PaintedShape<'a> {
    Rectangle(RoundedRect),
    Ellipse(Rect),
    Geometry(&'a dyn IGeometryImpl),
    Line(Point, Point),
    GlyphRun(&'a dyn IGlyphRunImpl),
}

impl PaintedShape<'_> {
    /// The area the shape covers when it is filled.
    fn bounds(&self) -> Rect {
        match *self {
            PaintedShape::Rectangle(rect) => rect.rect,
            PaintedShape::Ellipse(rect) => rect,
            PaintedShape::Geometry(geometry) => geometry.bounds(),
            PaintedShape::Line(p1, p2) => Rect::from_points(Point::new(p1.x.min(p2.x), p1.y.min(p2.y)), Point::new(p1.x.max(p2.x), p1.y.max(p2.y))),
            PaintedShape::GlyphRun(glyph_run) => glyph_run.bounds(),
        }
    }

    /// Draws the shape with `brush` and `pen`.
    fn draw(&self, canvas: &mut dyn IDrawingContextImpl, brush: Option<&dyn IBrush>, pen: Option<&dyn IPen>) {
        match *self {
            PaintedShape::Rectangle(rect) => canvas.draw_rectangle(brush, pen, rect, &BoxShadows::default()),
            PaintedShape::Ellipse(rect) => canvas.draw_ellipse(brush, pen, rect),
            PaintedShape::Geometry(geometry) => canvas.draw_geometry(brush, pen, geometry),
            PaintedShape::Line(p1, p2) => canvas.draw_line(pen, p1, p2),
            PaintedShape::GlyphRun(glyph_run) => {
                if let Some(brush) = brush {
                    canvas.draw_glyph_run(Some(brush), glyph_run);
                }
            }
        }
    }
}

/// An opaque pen of the form of `pen`: the coverage of its stroke.
fn coverage_pen(pen: &dyn IPen) -> ImmutablePen {
    let white: Rc<dyn IImmutableBrush> = Rc::new(ImmutableSolidColorBrush::new(Colors::WHITE));
    let dash_style = pen
        .dash_style()
        .map(|dash_style| Rc::new(ImmutableDashStyle::new(dash_style.dashes().as_deref(), dash_style.offset())));
    ImmutablePen::new(Some(white), pen.thickness(), dash_style, pen.line_cap(), pen.line_join(), pen.miter_limit())
}

struct PaintedBrushHooks {
    painted_brush_of: fn(&Rc<dyn IServerObject>) -> Option<Rc<dyn IBrush>>,
    paint: fn(&mut dyn IDrawingContextImpl, &Rc<dyn IServerObject>, Rect),
    can_isolate: fn(&Rc<dyn IServerObject>, usize) -> bool,
}

static PAINTED_BRUSH_HOOKS: std::sync::OnceLock<PaintedBrushHooks> = std::sync::OnceLock::new();

#[inline]
pub(crate) fn install_painted_brush_hooks() {
    let _ = PAINTED_BRUSH_HOOKS.set(PaintedBrushHooks {
        painted_brush_of,
        paint: paint_composition_brush,
        can_isolate: can_isolate_brush,
    });
}

fn can_isolate_brush(brush: &Rc<dyn IServerObject>, depth: usize) -> bool {
    use crate::brushes::{ServerCompositionEffectBrush, ServerXamlCompositionBrush};
    if depth >= 32 {
        return false;
    }
    if let Some(effect) = brush.as_any().downcast_ref::<ServerCompositionEffectBrush>() {
        return effect.can_paint_in_isolation();
    }
    if let Some(xaml) = brush.as_any().downcast_ref::<ServerXamlCompositionBrush>() {
        // Keep the graph's single-image opacity path for translucent
        // wrappers, even on contexts that flatten ordinary opacity.
        return xaml.brush_props().opacity() == 1.0
            && xaml.composition_brush().is_some_and(|brush| can_isolate_brush(&brush, depth + 1));
    }
    false
}

/// Calls [`painted_brush_of`] only if at least one painted composition brush has been created.
#[inline]
pub(crate) fn try_painted_brush_of(object: &Rc<dyn IServerObject>) -> Option<Rc<dyn IBrush>> {
    PAINTED_BRUSH_HOOKS.get().and_then(|hooks| (hooks.painted_brush_of)(object))
}

impl CompositionPaintedBrush {
    /// The brush for the server-side composition brush `object`.
    pub fn new(object: Rc<dyn IServerObject>) -> CompositionPaintedBrush {
        install_painted_brush_hooks();
        CompositionPaintedBrush { object }
    }

    /// The server-side brush.
    pub fn object(&self) -> &Rc<dyn IServerObject> {
        &self.object
    }

    /// The painted brush `brush` is, if it is one.
    pub fn of(brush: Option<&dyn IBrush>) -> Option<&CompositionPaintedBrush> {
        brush?.as_any().downcast_ref::<CompositionPaintedBrush>()
    }

    /// Paints the brush over `rect`.
    pub fn paint(&self, canvas: &mut dyn IDrawingContextImpl, rect: Rect) {
        if let Some(hooks) = PAINTED_BRUSH_HOOKS.get() {
            (hooks.paint)(canvas, &self.object, rect);
        }
    }

    /// Fills `shape` with the brush: inside a clip of the shape for a
    /// rectangle, an ellipse and a geometry; inside the coverage of the
    /// shape (a destination-in layer) for a glyph run.
    pub(crate) fn fill(&self, canvas: &mut dyn IDrawingContextImpl, shape: PaintedShape<'_>) {
        match shape {
            PaintedShape::Rectangle(rect) => {
                canvas.push_clip_rounded(rect);
                self.paint(canvas, rect.rect);
                canvas.pop_clip();
            }
            PaintedShape::Ellipse(rect) => {
                canvas.push_clip_rounded(RoundedRect::from_radius_xy(rect, rect.width / 2.0, rect.height / 2.0));
                self.paint(canvas, rect);
                canvas.pop_clip();
            }
            PaintedShape::Geometry(geometry) => {
                canvas.push_geometry_clip(geometry);
                self.paint(canvas, geometry.bounds());
                canvas.pop_geometry_clip();
            }
            PaintedShape::Line(..) => {}
            PaintedShape::GlyphRun(_) => self.paint_through_coverage(canvas, shape, shape.bounds(), None),
        }
    }

    /// Strokes `shape` with `pen`, whose brush is this one: the brush is
    /// painted over the bounds of the stroke inside the coverage of the
    /// stroke.
    pub(crate) fn stroke(&self, canvas: &mut dyn IDrawingContextImpl, pen: &dyn IPen, shape: PaintedShape<'_>) {
        let reach = pen.thickness().max(0.0) + pen.miter_limit().max(1.0) * pen.thickness().max(0.0) / 2.0;
        let bounds = shape.bounds().inflate(reach);
        let coverage = coverage_pen(pen);
        self.paint_through_coverage(canvas, shape, bounds, Some(&coverage));
    }

    /// Paints the brush over `bounds` in a layer, then keeps what the shape
    /// covers (drawn with an opaque brush, or with `pen`) with
    /// destination-in. Without the layers of the drawing context nothing is
    /// drawn.
    fn paint_through_coverage(
        &self,
        canvas: &mut dyn IDrawingContextImpl,
        shape: PaintedShape<'_>,
        bounds: Rect,
        pen: Option<&ImmutablePen>,
    ) {
        if canvas.as_drawing_context_impl_with_layer_effects().is_none() || bounds.width <= 0.0 || bounds.height <= 0.0 {
            return;
        }
        // The outer stroke/glyph mask needs the same bound as the graph it
        // contains. Otherwise a small effect still creates window-sized masks.
        let transform = canvas.transform();
        let pixels = bounds.transform_to_aabb(transform);
        let (x, y) = (pixels.x.floor(), pixels.y.floor());
        let (width, height) = (pixels.right().ceil() - x, pixels.bottom().ceil() - y);
        let can_isolate = PAINTED_BRUSH_HOOKS.get().is_some_and(|hooks| (hooks.can_isolate)(&self.object, 0));
        if canvas.prefers_bounded_effect_targets() && can_isolate && transform.try_invert().is_some()
            && [x, y, width, height].iter().all(|v| v.is_finite())
            && width > 0.0 && height > 0.0 && width <= 16384.0 && height <= 16384.0 {
            let layer = canvas.create_temporary_layer(crate::PixelSize::new(width as i32, height as i32));
            let mut context = layer.create_drawing_context();
            if context.as_drawing_context_impl_with_layer_effects().is_some() {
                context.clear(Colors::TRANSPARENT);
                context.set_transform(transform * crate::Matrix::create_translation(-x, -y));
                with_bounded_effect_context(&mut *context, |context| self.paint_coverage(context, shape, bounds, pen));
                context.dispose();
                canvas.push_render_options(crate::media::RenderOptions::default());
                canvas.set_transform(crate::Matrix::IDENTITY);
                canvas.draw_bitmap(&*layer, 1.0, Rect::new(0.0, 0.0, width, height), Rect::new(x, y, width, height));
                canvas.set_transform(transform);
                canvas.pop_render_options();
                layer.dispose();
                return;
            }
            context.dispose();
            layer.dispose();
        }
        self.paint_coverage(canvas, shape, bounds, pen);
    }

    fn paint_coverage(&self, canvas: &mut dyn IDrawingContextImpl, shape: PaintedShape<'_>, bounds: Rect, pen: Option<&ImmutablePen>) {
        // The coverage can never contribute outside these bounds. A backend whose layers have
        // the size of its target gets that limit as a clip before it allocates the paint and
        // mask layers; the layers of every other backend are limited by their bounds.
        let clipped = canvas.prefers_bounded_effect_targets();
        if clipped {
            canvas.push_clip(bounds);
        }
        canvas.push_layer(bounds);
        self.paint(canvas, bounds);
        if let Some(layers) = canvas.as_drawing_context_impl_with_layer_effects() {
            layers.push_blend_layer(bounds, BitmapBlendingMode::DestinationIn);
        }
        let white = ImmutableSolidColorBrush::new(Colors::WHITE);
        match pen {
            Some(pen) => shape.draw(canvas, None, Some(pen)),
            None => shape.draw(canvas, Some(&white), None),
        }
        if let Some(layers) = canvas.as_drawing_context_impl_with_layer_effects() {
            layers.pop_blend_layer();
        }
        canvas.pop_layer();
        if clipped {
            canvas.pop_clip();
        }
    }
}

impl IBrush for CompositionPaintedBrush {
    fn opacity(&self) -> f64 {
        1.0
    }

    fn transform(&self) -> Option<Rc<dyn ITransform>> {
        None
    }

    fn transform_origin(&self) -> RelativePoint {
        RelativePoint::default()
    }

    fn relative_transform(&self) -> Option<Rc<dyn ITransform>> {
        None
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// Draws what render data draws with a brush and a pen, painting the brush
/// or the brush of the pen when it is a [`CompositionPaintedBrush`].
pub fn draw_with_painted_brushes(
    canvas: &mut dyn IDrawingContextImpl,
    brush: Option<&dyn IBrush>,
    pen: Option<&dyn IPen>,
    shape: PaintedShape<'_>,
    box_shadows: Option<&BoxShadows>,
) -> bool {
    if PAINTED_BRUSH_HOOKS.get().is_none() {
        return false;
    }
    let painted_fill = CompositionPaintedBrush::of(brush);
    let pen_brush = pen.and_then(|pen| pen.brush());
    let painted_stroke = CompositionPaintedBrush::of(pen_brush.as_deref());
    if painted_fill.is_none() && painted_stroke.is_none() {
        return false;
    }
    // The shadows first, under the fill.
    if let (Some(box_shadows), PaintedShape::Rectangle(rect)) = (box_shadows, shape) {
        if box_shadows.count() > 0 {
            canvas.draw_rectangle(None, None, rect, box_shadows);
        }
    }
    match painted_fill {
        Some(painted) => painted.fill(canvas, shape),
        None => {
            if brush.is_some() {
                shape.draw(canvas, brush, None);
            }
        }
    }
    if let Some(pen) = pen {
        match painted_stroke {
            Some(painted) => painted.stroke(canvas, pen, shape),
            None => shape.draw(canvas, None, Some(pen)),
        }
    }
    true
}

/// The painted brush of a server-side composition brush that the drawing
/// contexts cannot draw (effect, backdrop, host backdrop, surface,
/// nine-grid, mask and XAML brushes); `None` for any other object.
pub(crate) fn painted_brush_of(object: &Rc<dyn IServerObject>) -> Option<Rc<dyn IBrush>> {
    is_painted_composition_brush(&**object).then(|| Rc::new(CompositionPaintedBrush::new(object.clone())) as Rc<dyn IBrush>)
}

/// Whether `object` is a composition brush that [`paint_composition_brush`]
/// paints itself rather than handing it to the drawing context.
pub(crate) fn is_painted_composition_brush(object: &dyn IServerObject) -> bool {
    use crate::brushes::{
        ServerCompositionBackdropBrush, ServerCompositionEffectBrush, ServerCompositionMaskBrush,
        ServerCompositionNineGridBrush, ServerCompositionSurfaceBrush,
    };
    let any = object.as_any();
    any.is::<ServerCompositionSurfaceBrush>()
        || any.is::<ServerCompositionNineGridBrush>()
        || any.is::<ServerCompositionMaskBrush>()
        || any.is::<ServerCompositionEffectBrush>()
        || any.is::<ServerCompositionBackdropBrush>()
        || any.is::<crate::brushes::ServerCompositionHostBackdropBrush>()
        || any.is::<crate::brushes::ServerXamlCompositionBrush>()
}
