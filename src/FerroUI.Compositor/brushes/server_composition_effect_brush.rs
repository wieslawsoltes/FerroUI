//! The server-side counterparts of the WinUI effect and backdrop brushes:
//! the drawing of an effect graph over its sources, as a brush and as the
//! effect of a layer visual.

use super::{paint_composition_brush, ServerCompositionSurfaceBrush};
use crate::media::immutable::ImmutableSolidColorBrush;
use crate::media::imaging::BitmapBlendingMode;
use crate::media::{
    BoxShadows, Color, ColorMatrix, ColorMatrixAlphaMode, EffectExtensions, IEffect, ImmutableBlurEffect,
    ImmutableDropShadowEffect,
};
use crate::platform::{
    AlphaFormat, IBitmapImpl, IDrawingContextImpl, PixelFormat, PixelFormats, PixelOperation,
    SharedBitmapImpl,
};
use crate::effects::{
    blur_amount_to_radius, EffectColor, EffectGraph, EffectMatrix, EffectNode, EffectNodeKind,
    EffectScalar, PixelOp,
};
use ferroui_rendering_contracts::rendering::composition::effects::wgsl_effect_graph::{
    compile_wgsl_effect_graph, lower_effect_graph_to_wgsl, CompiledWgslEffectGraph, WgslPixelFormat,
};
use crate::generated::{ServerCompositionBrushHooks, ServerCompositionBrushProps};
use crate::server::{
    impl_server_render_resource, IAnimatedServerObject, IServerObject, IServerPaintedBrush, IServerRenderResource,
    IServerRenderResourceObserver, ServerCompositionPropertySet, ServerCompositor, ServerObjectId,
    ServerRenderResource,
};
use crate::transport::BatchStreamReader;
use crate::{Matrix, PixelSize, Rect, RoundedRect, Thickness, Vector};
use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::Duration;

/// The changes of an effect brush that one batch carries: the property set
/// of the brush (with the first batch), the brushes bound to its source
/// parameters (when they changed), and any portable WGSL graph override.
pub(crate) struct EffectBrushChanges {
    pub(crate) properties: Option<ServerObjectId>,
    pub(crate) sources: Option<Vec<(String, Option<ServerObjectId>)>>,
    pub(crate) portable_wgsl_graph: Option<Option<Arc<CompiledWgslEffectGraph>>>,
}

/// Tracks which execution path [`ServerCompositionEffectBrush::push_for_layer`] took so
/// [`ServerCompositionEffectBrush::pop_for_layer`] pops the exact matching GPU/canvas state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WgslLayerPushKind {
    /// Whole graph rendered via `draw_compiled_effect_graph` and children clipped away.
    WgslWholeGraph,
    /// Layer scope pushed via `IDrawingContextImplWithEffectGraph::push_effect_graph_layer`.
    WgslLayerEffect,
    /// Legacy `EffectGraphPainter::push_around_layer` fallback.
    Legacy { pushed_opacity: bool },
}

/// Result of evaluating an effect graph into a bounded temporary layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BoundedPaintOutcome {
    Painted,
    Skipped,
    Failed,
}

/// Which side of the composed layer of a layer visual is drawn.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LayerPhase {
    /// Before the children: what is under the layer, and what wraps it is
    /// pushed.
    Before,
    /// After the children: what wraps the layer is popped, and what is over
    /// it is drawn.
    After,
}

fn is_empty(rect: &Rect) -> bool {
    rect.width <= 0.0 || rect.height <= 0.0
}

/// The server-side counterpart of a
/// [`CompositionEffectBrush`](super::CompositionEffectBrush), painted by
/// the visuals that show it ([`paint_composition_brush`]) and applied by
/// the layer visuals whose effect it is.
///
/// The animatable properties of the graph are read from the property set
/// of the brush (its `Properties`), whose changes invalidate the brush.
pub struct ServerCompositionEffectBrush {
    this: Weak<ServerCompositionEffectBrush>,
    base: ServerRenderResource,
    props: ServerCompositionBrushProps,
    graph: Arc<EffectGraph>,
    properties: RefCell<Option<Rc<ServerCompositionPropertySet>>>,
    sources: RefCell<Vec<(String, Option<Rc<dyn IServerObject>>)>>,
    /// Set while the brush paints: a source that contains the brush is not
    /// painted inside itself.
    painting: Cell<bool>,
    /// The image an unbound source parameter is drawn as, in the prewarm
    /// of the GPU programs ([`paint_effect_graph_for_prewarm`]); `None` for
    /// a brush of a visual, whose unbound sources draw nothing.
    stand_in: RefCell<Option<Arc<SharedBitmapImpl>>>,
    /// Explicit precompiled portable WGSL effect graph override (e.g. from
    /// `SystemBackdropController` / `MaterialEffectPreset::compile`), prioritized over
    /// lazy lowering of `graph` on backends supporting `IDrawingContextImplWithEffectGraph`.
    portable_wgsl_override: RefCell<Option<Arc<CompiledWgslEffectGraph>>>,
    /// Lazily lowered & pass-fused compiled WGSL effect graph for GPU backends supporting
    /// `IDrawingContextImplWithEffectGraph`. Cached once per brush; animated property changes
    /// update uniform slices in place without recompiling pipelines.
    compiled_wgsl: RefCell<Option<Option<Arc<CompiledWgslEffectGraph>>>>,
    /// Active layer-push stack pairing `push_for_layer` with `pop_for_layer`.
    wgsl_layer_stack: RefCell<Vec<WgslLayerPushKind>>,
}

impl ServerCompositionEffectBrush {
    /// Creates the brush for the graph of its factory, active: the UI-thread
    /// brush activates its server object when it is created.
    pub(crate) fn new(compositor: &Rc<ServerCompositor>, graph: Arc<EffectGraph>) -> Rc<ServerCompositionEffectBrush> {
        crate::drawing::install_painted_brush_hooks();
        let brush = Rc::new_cyclic(|this: &Weak<ServerCompositionEffectBrush>| ServerCompositionEffectBrush {
            this: this.clone(),
            base: ServerRenderResource::new(
                compositor,
                this.clone() as Weak<dyn IAnimatedServerObject>,
                this.clone() as Weak<dyn IServerRenderResource>,
            ),
            props: ServerCompositionBrushProps::new(),
            graph,
            properties: RefCell::new(None),
            sources: RefCell::new(Vec::new()),
            painting: Cell::new(false),
            stand_in: RefCell::new(None),
            portable_wgsl_override: RefCell::new(None),
            compiled_wgsl: RefCell::new(None),
            wgsl_layer_stack: RefCell::new(Vec::new()),
        });
        brush.base.object().activate();
        brush
    }

    /// The properties of the generated `ServerCompositionBrush`.
    pub fn brush_props(&self) -> &ServerCompositionBrushProps {
        &self.props
    }

    pub fn is_disposed(&self) -> bool {
        self.base.is_disposed()
    }

    /// Whether the factory of the brush loaded its effect (otherwise the
    /// brush draws nothing).
    pub fn is_loaded(&self) -> bool {
        self.graph.is_loaded() || self.portable_wgsl_override.borrow().is_some()
    }

    /// The property set of the brush, once the first batch arrived.
    pub fn properties(&self) -> Option<Rc<ServerCompositionPropertySet>> {
        self.properties.borrow().clone()
    }

    /// Sets or clears an explicit precompiled portable WGSL effect graph override.
    pub fn set_portable_wgsl_graph(&self, graph: Option<Arc<CompiledWgslEffectGraph>>) {
        *self.portable_wgsl_override.borrow_mut() = graph;
        self.base.core().invalidated(self);
    }

    /// Returns (lazily compiling and caching) the pass-fused [`CompiledWgslEffectGraph`]
    /// lowered from this brush's [`EffectGraph`], or its explicit portable WGSL override if set.
    pub fn compiled_wgsl_graph(&self) -> Option<Arc<CompiledWgslEffectGraph>> {
        if let Some(override_graph) = self.portable_wgsl_override.borrow().as_ref() {
            return Some(override_graph.clone());
        }
        if let Some(cached) = self.compiled_wgsl.borrow().as_ref() {
            return cached.clone();
        }
        let lowered = EffectGraphPainter::lower_to_wgsl_graph(&self.graph, WgslPixelFormat::Rgba8Unorm)
            .map(Arc::new);
        *self.compiled_wgsl.borrow_mut() = Some(lowered.clone());
        lowered
    }

    /// Evaluates dynamic per-pass uniform float slices for `compiled` from this brush's live
    /// [`ServerCompositionPropertySet`] and target `rect`, without triggering shader rebuilds.
    ///
    /// Color properties are packed premultiplied for bindings where
    /// [`UniformSlotBinding::expects_premultiplied_color`] is `true` (e.g. `ColorSource`) and
    /// straight RGBA for bindings expecting unpremultiplied channels (e.g. `Tint`, `DropShadow`).
    #[inline(never)]
    pub fn evaluate_wgsl_pass_uniforms(
        &self,
        compiled: &CompiledWgslEffectGraph,
        rect: Rect,
    ) -> Vec<Vec<f32>> {
        let mut buffers = compiled.create_mutable_uniform_buffers();
        compiled.write_viewport_uniforms(&mut buffers, rect.width as f32, rect.height as f32);
        let Some(properties) = self.properties.borrow().clone() else {
            return buffers;
        };
        for (p_idx, pass) in compiled.passes.iter().enumerate() {
            for binding in &pass.uniform_bindings {
                let value = properties.get_value(&binding.name);
                if let Some(scalar) = value.try_cast::<f64>() {
                    let s = scalar as f32;
                    if s.is_finite() {
                        let dest = binding.float_offset;
                        let count = 1usize.min(binding.float_count);
                        if count > 0 && dest + count <= buffers[p_idx].len() {
                            buffers[p_idx][dest] = s;
                        }
                    }
                } else if let Some(color) = value.try_cast::<Color>() {
                    let a = f32::from(color.a) / 255.0;
                    let rgba = if binding.expects_premultiplied_color() {
                        [
                            f32::from(color.r) / 255.0 * a,
                            f32::from(color.g) / 255.0 * a,
                            f32::from(color.b) / 255.0 * a,
                            a,
                        ]
                    } else {
                        [
                            f32::from(color.r) / 255.0,
                            f32::from(color.g) / 255.0,
                            f32::from(color.b) / 255.0,
                            a,
                        ]
                    };
                    let dest = binding.float_offset;
                    let count = rgba.len().min(binding.float_count);
                    if count > 0 && dest + count <= buffers[p_idx].len() {
                        buffers[p_idx][dest..dest + count].copy_from_slice(&rgba[..count]);
                    }
                }
            }
        }
        buffers
    }

    /// Collects bitmap inputs deterministically matching `lower_effect_graph_to_wgsl` slot
    /// assignments (`Content`, `ChildImage(0..7)`).
    ///
    /// When `skip_first_content` is `true` (layer visual effect mode), the first non-backdrop
    /// parameter is satisfied by the captured layer children (`Content`), so only subsequent
    /// non-backdrop parameters are collected for `ChildImage(0..7)`.
    ///
    /// Returns `None` whenever any required non-backdrop slot cannot be deterministically bound
    /// (preventing silent index shifting of subsequent `ChildImage` slots) so the caller falls
    /// back cleanly to `EffectGraphPainter`.
    fn collect_wgsl_source_bitmaps(
        &self,
        compiled: &CompiledWgslEffectGraph,
        skip_first_content: bool,
    ) -> Option<Vec<Arc<SharedBitmapImpl>>> {
        let mut owned_bitmaps: Vec<Arc<SharedBitmapImpl>> = Vec::new();
        let mut skipped_content = false;
        for param in &compiled.source_parameters {
            if param.eq_ignore_ascii_case("Backdrop") {
                if let Some(source) = self.source(param) {
                    if self.is_self(&source)
                        || !source.as_any().is::<ServerCompositionBackdropBrush>()
                    {
                        return None;
                    }
                }
                continue;
            }
            if skip_first_content && !skipped_content {
                skipped_content = true;
                continue;
            }
            let Some(source) = self.source(param) else {
                let stand_in = self.stand_in.borrow().clone()?;
                owned_bitmaps.push(stand_in);
                continue;
            };
            if self.is_self(&source) {
                return None;
            }
            // Non-backdrop parameters occupy fixed `Content`/`ChildImage(i)` slots in the
            // lowered WGSL graph; skipping a backdrop-bound non-"Backdrop" parameter would
            // shift every subsequent slot, so fall back to `EffectGraphPainter`.
            if source.as_any().is::<ServerCompositionBackdropBrush>() {
                return None;
            }
            let surface_brush = source.as_any().downcast_ref::<ServerCompositionSurfaceBrush>()?;
            let bitmap = surface_brush.surface().and_then(|s| s.bitmap())?;
            owned_bitmaps.push(bitmap);
        }
        Some(owned_bitmaps)
    }

    /// Attempts to execute this brush's cached [`CompiledWgslEffectGraph`] in a single GPU
    /// command encoder via `IDrawingContextImplWithEffectGraph`, returning `false` so callers
    /// fall back cleanly to the legacy bounded / recursive [`EffectGraphPainter`].
    #[inline(never)]
    fn try_paint_wgsl_effect_graph(
        &self,
        canvas: &mut dyn IDrawingContextImpl,
        rect: Rect,
        opacity: f64,
    ) -> bool {
        if canvas.as_drawing_context_impl_with_effect_graph().is_none() {
            return false;
        }
        let Some(compiled) = self.compiled_wgsl_graph() else {
            return false;
        };
        if !canvas
            .as_drawing_context_impl_with_effect_graph()
            .is_some_and(|ctx| ctx.supports_compiled_effect_graph(&compiled))
        {
            return false;
        }

        let Some(owned_bitmaps) = self.collect_wgsl_source_bitmaps(&compiled, false) else {
            return false;
        };

        let pass_uniforms = self.evaluate_wgsl_pass_uniforms(&compiled, rect);
        let override_slices: Vec<&[f32]> = pass_uniforms.iter().map(Vec::as_slice).collect();
        let bitmap_refs: Vec<&dyn IBitmapImpl> = owned_bitmaps
            .iter()
            .map(|b| -> &dyn IBitmapImpl { &**b })
            .collect();

        canvas
            .as_drawing_context_impl_with_effect_graph()
            .is_some_and(|wgsl_ctx| {
                wgsl_ctx.draw_compiled_effect_graph(
                    rect,
                    &compiled,
                    &override_slices,
                    &bitmap_refs,
                    opacity,
                )
            })
    }

    /// The brush bound to the source parameter `name`.
    pub fn source(&self, name: &str) -> Option<Rc<dyn IServerObject>> {
        self.sources.borrow().iter().find(|(existing, _)| existing == name).and_then(|(_, source)| source.clone())
    }

    fn subscription_key(&self) -> usize {
        self.this.as_ptr() as *const () as usize
    }

    fn observer(&self) -> Option<Rc<dyn IServerRenderResourceObserver>> {
        self.this.upgrade().map(|this| this as Rc<dyn IServerRenderResourceObserver>)
    }

    /// Follows the changes of the entries of the property set: they are the
    /// animatable properties of the graph.
    fn set_properties(&self, properties: Option<Rc<ServerCompositionPropertySet>>) {
        if let Some(old) = self.properties.borrow().as_ref() {
            old.changed().remove(self.subscription_key());
        }
        if let Some(new) = &properties {
            let weak = self.this.clone();
            new.changed().add(
                self.subscription_key(),
                Rc::new(move || {
                    if let Some(brush) = weak.upgrade() {
                        brush.base.core().invalidated(&*brush);
                    }
                }),
            );
        }
        *self.properties.borrow_mut() = properties;
    }

    /// Whether `source` is this brush.
    fn is_self(&self, source: &Rc<dyn IServerObject>) -> bool {
        std::ptr::addr_eq(Rc::as_ptr(source), self.this.as_ptr())
    }

    /// Binds the source parameters, observing the render resources among the
    /// bound brushes (a change of a source redraws the effect).
    fn set_sources(&self, sources: Vec<(String, Option<Rc<dyn IServerObject>>)>) {
        let old = std::mem::replace(&mut *self.sources.borrow_mut(), sources);
        let Some(observer) = self.observer() else { return };
        let resources = |sources: &[(String, Option<Rc<dyn IServerObject>>)]| -> Vec<Rc<dyn IServerRenderResource>> {
            sources
                .iter()
                .filter_map(|(_, source)| source.clone())
                .filter(|source| !self.is_self(source))
                .filter_map(|source| source.as_render_resource())
                .collect()
        };
        for resource in resources(old.as_slice()) {
            resource.remove_observer(&observer);
        }
        let new = resources(self.sources.borrow().as_slice());
        for resource in new {
            resource.add_observer(&observer);
        }
    }

    /// Paints the brush over `rect`, in the coordinates of `canvas`: the
    /// graph over its bound sources. A brush whose factory did not load its
    /// effect paints nothing.
    pub fn paint(&self, canvas: &mut dyn IDrawingContextImpl, rect: Rect) {
        let _ = self.try_paint(canvas, rect);
    }

    /// Paints the brush over `rect`, returning `false` when a bounded offscreen
    /// render target failed (`is_corrupted`) so a caller such as
    /// [`ServerXamlCompositionBrush`](super::ServerXamlCompositionBrush) can
    /// substitute its fallback colour instead of leaving a transparent cutout.
    pub(crate) fn try_paint(&self, canvas: &mut dyn IDrawingContextImpl, rect: Rect) -> bool {
        let opacity = self.props.opacity();
        if opacity <= 0.0 || is_empty(&rect) || self.painting.replace(true) {
            return true;
        }
        if self.try_paint_wgsl_effect_graph(canvas, rect, opacity) {
            self.painting.set(false);
            return true;
        }
        let Some(root) = self.graph.root.as_ref() else {
            self.painting.set(false);
            return true;
        };
        // Pointwise graphs never need pixels outside the brush. On a backend whose pushed
        // layers have the size of its target (`prefers_bounded_effect_targets`) the complete
        // graph is evaluated in one bounded target, so every nested blend/matrix layer stays
        // small. A color matrix enclosing a hard-border blur needs a padded target even on a
        // backend with bounded layers. The matrix frame can otherwise cut off the pixels
        // outside the visible output that the blur needs to sample.
        let already_bounded = opacity == 1.0 && self.can_paint_bounded(root)
            && crate::drawing::is_bounded_effect_context(canvas);
        let prefers_bounded = canvas.prefers_bounded_effect_targets();
        let root_is_matrix = matches!(&root.kind, EffectNodeKind::ColorMatrix { .. });
        if !already_bounded && (prefers_bounded || root_is_matrix) {
            if let Some(padding) = self.bounded_padding(root).filter(|&padding| prefers_bounded || padding > 0.0) {
                match self.paint_bounded(root, canvas, rect, opacity, padding) {
                    BoundedPaintOutcome::Painted => {
                        self.painting.set(false);
                        return true;
                    }
                    BoundedPaintOutcome::Failed => {
                        self.painting.set(false);
                        return false;
                    }
                    BoundedPaintOutcome::Skipped => {}
                }
            }
        }
        if opacity != 1.0 {
            canvas.push_opacity(opacity, Some(rect));
        }
        self.painter().paint_node(root, canvas, rect);
        if opacity != 1.0 {
            canvas.pop_opacity();
        }
        self.painting.set(false);
        true
    }

    pub(crate) fn can_paint_in_isolation(&self) -> bool {
        self.graph.root.as_ref().is_some_and(|root| self.can_paint_bounded(root))
    }

    fn can_paint_bounded(&self, node: &EffectNode) -> bool {
        match &node.kind {
            EffectNodeKind::GaussianBlur { .. }
            | EffectNodeKind::Shadow { .. }
            | EffectNodeKind::ConvolveMatrix { .. } => false,
            EffectNodeKind::Parameter(name) => self.source(name).is_none_or(|source| {
                source.as_any().is::<ServerCompositionSurfaceBrush>()
            }),
            _ => node.sources().iter().all(|source| self.can_paint_bounded(source)),
        }
    }

    fn bounded_padding(&self, node: &EffectNode) -> Option<f64> {
        match &node.kind {
            EffectNodeKind::GaussianBlur { amount, hard: true, source } => {
                let radius = self.painter().blur_radius(amount);
                let padding = EffectGraphPainter::blur_reach(radius) + self.bounded_padding(source)?;
                padding.is_finite().then_some(padding)
            }
            EffectNodeKind::GaussianBlur { .. } | EffectNodeKind::Shadow { .. }
            | EffectNodeKind::ConvolveMatrix { .. } => None,
            EffectNodeKind::Parameter(name) => self.source(name).map_or(Some(0.0), |source| {
                // Host backdrops intentionally clear the destination window;
                // ordinary source-over composition of a temporary cannot do it.
                (source.as_any().is::<ServerCompositionSurfaceBrush>()
                    || source.as_any().is::<ServerCompositionBackdropBrush>()).then_some(0.0)
            }),
            _ => node.sources().iter().try_fold(0.0_f64, |padding, source| {
                Some(padding.max(self.bounded_padding(source)?))
            }),
        }
    }

    fn paint_bounded(&self, root: &EffectNode, canvas: &mut dyn IDrawingContextImpl, rect: Rect, opacity: f64, padding: f64) -> BoundedPaintOutcome {
        fn has_intermediates(node: &EffectNode) -> bool {
            match &node.kind {
                EffectNodeKind::Border { source, .. } => has_intermediates(source),
                EffectNodeKind::Composite { mode: BitmapBlendingMode::SourceOver, sources } => sources.iter().any(has_intermediates),
                _ => !node.sources().is_empty(),
            }
        }
        // Leaves, plain tiling and source-over collections need no scratch target.
        if !has_intermediates(root) || canvas.as_drawing_context_impl_with_layer_effects().is_none() {
            return BoundedPaintOutcome::Skipped;
        }
        let transform = canvas.transform();
        if transform.try_invert().is_none() {
            return BoundedPaintOutcome::Skipped;
        }
        let bounds = rect.inflate(padding).transform_to_aabb(transform);
        let (x, y) = (bounds.x.floor(), bounds.y.floor());
        let (width, height) = (bounds.right().ceil() - x, bounds.bottom().ceil() - y);
        if ![x, y, width, height].iter().all(|v| v.is_finite())
            || width <= 0.0 || height <= 0.0 || width > 16384.0 || height > 16384.0 {
            return BoundedPaintOutcome::Skipped;
        }
        // A bounded layer backend allocates the matrix pass at the requested
        // size, so a matrix around a hard blur needs to carry the sampling halo
        // into that pass as well as into the scratch target itself.
        let padded_matrix = match &root.kind {
            EffectNodeKind::ColorMatrix { matrix, alpha_mode, source } if padding > 0.0 => {
                Some((matrix, alpha_mode, source))
            }
            _ => None,
        };
        let layer = canvas.create_temporary_layer(PixelSize::new(width as i32, height as i32));
        {
            let mut context = layer.create_drawing_context();
            if context.as_drawing_context_impl_with_layer_effects().is_none() {
                context.dispose();
                layer.dispose();
                return BoundedPaintOutcome::Skipped;
            }
            if canvas.as_drawing_context_impl_with_effects().is_some()
                && context.as_drawing_context_impl_with_effects().is_none() {
                context.dispose();
                layer.dispose();
                return BoundedPaintOutcome::Skipped;
            }
            context.clear(crate::media::Colors::TRANSPARENT);
            context.set_transform(transform * Matrix::create_translation(-x, -y));
            crate::server::with_canvas_origin(Vector::new(x, y), || {
                let painter = self.painter();
                if let Some((matrix, alpha_mode, source)) = padded_matrix {
                    let pushed = EffectGraphPainter::push_matrix(
                        &mut *context, rect.inflate(padding), &painter.matrix(matrix), *alpha_mode,
                    );
                    painter.paint_node_isolated(source, &mut *context, rect, true);
                    EffectGraphPainter::pop_matrix(&mut *context, pushed);
                } else {
                    painter.paint_node_isolated(root, &mut *context, rect, true);
                }
            });
            context.dispose();
        }
        if layer.is_corrupted() {
            layer.dispose();
            return BoundedPaintOutcome::Failed;
        }
        // The target is drawn pixel for pixel and source over, whatever interpolation and blend
        // mode the caller has pushed for its own drawing.
        canvas.push_render_options(crate::media::RenderOptions::default());
        // The extra pixels are input to the filters only. A colour matrix with
        // a bias can colour transparent pixels in the padded area.
        if padded_matrix.is_some() {
            canvas.push_clip(rect);
        }
        canvas.set_transform(Matrix::IDENTITY);
        canvas.draw_bitmap(&*layer, opacity, Rect::new(0.0, 0.0, width, height), Rect::new(x, y, width, height));
        canvas.set_transform(transform);
        if padded_matrix.is_some() {
            canvas.pop_clip();
        }
        canvas.pop_render_options();
        layer.dispose();
        BoundedPaintOutcome::Painted
    }

    /// What a layer visual whose effect is the brush draws before its
    /// children, over `rect` (the bounds of the composed layer): the parts
    /// of the graph under the layer, and what wraps the layer (blurs,
    /// opacities) pushed. The children are the first source parameter of the
    /// graph; [`pop_for_layer`](Self::pop_for_layer) is called after them
    /// with the same rectangle.
    ///
    /// A graph without a source parameter is drawn whole and the children
    /// are not shown; a brush whose factory did not load its effect shows
    /// nothing.
    pub fn push_for_layer(&self, canvas: &mut dyn IDrawingContextImpl, rect: Rect) {
        let opacity = self.props.opacity();
        if opacity > 0.0
            && !is_empty(&rect)
            && canvas.as_drawing_context_impl_with_effect_graph().is_some()
        {
            if self.graph.layer_path.is_none() {
                if self.try_paint_wgsl_effect_graph(canvas, rect, opacity) {
                    canvas.push_clip(Rect::new(rect.x, rect.y, 0.0, 0.0));
                    self.wgsl_layer_stack.borrow_mut().push(WgslLayerPushKind::WgslWholeGraph);
                    return;
                }
            } else if self
                .graph
                .parameters
                .first()
                .is_some_and(|first| !first.eq_ignore_ascii_case("Backdrop"))
            {
                if let Some(compiled) = self.compiled_wgsl_graph() {
                    let supported = canvas
                        .as_drawing_context_impl_with_effect_graph()
                        .is_some_and(|ctx| ctx.supports_compiled_effect_graph(&compiled));
                    if supported {
                        if let Some(owned_bitmaps) = self.collect_wgsl_source_bitmaps(&compiled, true) {
                            let pass_uniforms = self.evaluate_wgsl_pass_uniforms(&compiled, rect);
                            let override_slices: Vec<&[f32]> =
                                pass_uniforms.iter().map(Vec::as_slice).collect();
                            let bitmap_refs: Vec<&dyn IBitmapImpl> = owned_bitmaps
                                .iter()
                                .map(|b| -> &dyn IBitmapImpl { &**b })
                                .collect();
                            let pushed = canvas
                                .as_drawing_context_impl_with_effect_graph()
                                .is_some_and(|wgsl_ctx| {
                                    wgsl_ctx.push_effect_graph_layer(
                                        rect,
                                        &compiled,
                                        &override_slices,
                                        &bitmap_refs,
                                        opacity,
                                    )
                                });
                            if pushed {
                                self.wgsl_layer_stack
                                    .borrow_mut()
                                    .push(WgslLayerPushKind::WgslLayerEffect);
                                return;
                            }
                        }
                    }
                }
            }
        }
        let pushed_opacity = opacity != 1.0;
        if pushed_opacity {
            canvas.push_opacity(opacity.max(0.0), Some(rect));
        }
        self.painter().push_around_layer(&self.graph, canvas, rect);
        self.wgsl_layer_stack
            .borrow_mut()
            .push(WgslLayerPushKind::Legacy { pushed_opacity });
    }

    /// What a layer visual whose effect is the brush draws after its
    /// children: see [`push_for_layer`](Self::push_for_layer).
    pub fn pop_for_layer(&self, canvas: &mut dyn IDrawingContextImpl, rect: Rect) {
        match self.wgsl_layer_stack.borrow_mut().pop() {
            Some(WgslLayerPushKind::WgslWholeGraph) => {
                canvas.pop_clip();
            }
            Some(WgslLayerPushKind::WgslLayerEffect) => {
                if let Some(wgsl_ctx) = canvas.as_drawing_context_impl_with_effect_graph() {
                    wgsl_ctx.pop_effect_graph_layer();
                }
            }
            Some(WgslLayerPushKind::Legacy { pushed_opacity }) => {
                self.painter().pop_around_layer(&self.graph, canvas, rect);
                if pushed_opacity {
                    canvas.pop_opacity();
                }
            }
            None => {
                self.painter().pop_around_layer(&self.graph, canvas, rect);
                if self.props.opacity() != 1.0 {
                    canvas.pop_opacity();
                }
            }
        }
    }

    /// How far the output of the brush as the effect of a layer extends
    /// beyond the composed layer: the padding of the blurs around it.
    pub fn layer_padding(&self) -> Thickness {
        self.painter().layer_padding(&self.graph)
    }

    /// The painter of the graph of the brush: the values of its property
    /// set, the brushes bound to its source parameters.
    fn painter(&self) -> EffectGraphPainter<'_> {
        EffectGraphPainter::new(self)
    }
}

impl EffectGraphHost for ServerCompositionEffectBrush {
    /// The entry of the property set for an animatable member, the value of
    /// the description otherwise.
    fn scalar_value(&self, value: &EffectScalar) -> f64 {
        if let (Some(key), Some(properties)) = (&value.key, self.properties.borrow().as_ref()) {
            if let Some(current) = properties.get_value(key).try_cast::<f64>() {
                return current;
            }
        }
        value.value as f64
    }

    /// See [`scalar_value`](Self::scalar_value).
    fn color_value(&self, value: &EffectColor) -> Color {
        if let (Some(key), Some(properties)) = (&value.key, self.properties.borrow().as_ref()) {
            if let Some(current) = properties.get_value(key).try_cast::<Color>() {
                return current;
            }
        }
        value.value
    }

    /// The brush bound to the parameter; in the prewarm the image that
    /// stands in for it.
    fn paint_source(&self, name: &str, canvas: &mut dyn IDrawingContextImpl, rect: Rect) {
        if let Some(source) = self.source(name).filter(|source| !self.is_self(source)) {
            paint_composition_brush(canvas, &source, rect);
        } else if let Some(bitmap) = self.stand_in.borrow().clone() {
            draw_stand_in(&bitmap, canvas, rect);
        }
    }

    fn paint_tiled_source(&self, name: &str, canvas: &mut dyn IDrawingContextImpl, rect: Rect) -> bool {
        let source = self.source(name);
        match source.as_ref().and_then(|source| source.as_any().downcast_ref::<ServerCompositionSurfaceBrush>()) {
            Some(surface) => {
                surface.paint_tiled(canvas, rect);
                true
            }
            None => false,
        }
    }

    fn pixel_compositor(&self) -> Option<Rc<ServerCompositor>> {
        self.base.compositor()
    }
}

/// Where the painter of an effect graph reads the current values of the
/// animatable members and how it draws the source parameters: an effect
/// brush (its property set and bound brushes), the snapshot of a custom
/// effect (#455), the prewarm.
pub(crate) trait EffectGraphHost {
    /// The current value of a scalar member; the value of the description
    /// by default.
    fn scalar_value(&self, value: &EffectScalar) -> f64 {
        value.value as f64
    }

    /// The current value of a colour member; the value of the description
    /// by default.
    fn color_value(&self, value: &EffectColor) -> Color {
        value.value
    }

    /// Paints the source parameter `name` over `rect`; nothing by default.
    fn paint_source(&self, _name: &str, _canvas: &mut dyn IDrawingContextImpl, _rect: Rect) {}

    /// Paints the source parameter `name` tiled over `rect` (the input of a
    /// tiling border effect), when it is a surface; returns whether it did.
    fn paint_tiled_source(&self, _name: &str, _canvas: &mut dyn IDrawingContextImpl, _rect: Rect) -> bool {
        false
    }

    /// The compositor whose render interface draws the operations on
    /// pixels the drawing context cannot do itself; without one they draw
    /// nothing.
    fn pixel_compositor(&self) -> Option<Rc<ServerCompositor>> {
        None
    }
}

/// Paints the nodes of an effect graph with the layers and effects of a
/// drawing context: the painter the effect brushes, the layer visuals and
/// the custom effects of `Visual.Effect` (#455) share. The values of the
/// members and the sources come from its host.
pub(crate) struct EffectGraphPainter<'a> {
    host: &'a dyn EffectGraphHost,
}

impl<'a> EffectGraphPainter<'a> {
    /// A painter of the values and sources of `host`.
    pub(crate) fn new(host: &'a dyn EffectGraphHost) -> Self {
        Self { host }
    }

    /// Lowers and pass-fuses a loaded [`EffectGraph`] into a [`CompiledWgslEffectGraph`]
    /// targeting `output_format` for GPU backends supporting `IDrawingContextImplWithEffectGraph`.
    #[inline(never)]
    pub(crate) fn lower_to_wgsl_graph(
        graph: &EffectGraph,
        output_format: WgslPixelFormat,
    ) -> Option<CompiledWgslEffectGraph> {
        let ir = lower_effect_graph_to_wgsl(graph, output_format).ok()?;
        compile_wgsl_effect_graph(&ir).ok()
    }

    /// The current value of a scalar member.
    fn scalar(&self, value: &EffectScalar) -> f64 {
        self.host.scalar_value(value)
    }

    /// The current value of a colour member.
    fn color(&self, value: &EffectColor) -> Color {
        self.host.color_value(value)
    }

    /// The blur radius of the drawing contexts for a blur node, 0 for none.
    fn blur_radius(&self, amount: &EffectScalar) -> f64 {
        blur_amount_to_radius(self.scalar(amount))
    }

    /// A weight or opacity, clamped to 0..1.
    fn unit(&self, value: &EffectScalar) -> f64 {
        let value = self.scalar(value);
        if value.is_nan() {
            return 0.0;
        }
        value.clamp(0.0, 1.0)
    }

    /// True when `node` is guaranteed to paint zero alpha everywhere (e.g. a `ColorSource` with
    /// `a == 0` or an `Opacity` node at `0.0`).
    fn is_transparent_node(&self, node: &EffectNode) -> bool {
        match &node.kind {
            EffectNodeKind::ColorSource(color) => self.color(color).a == 0,
            EffectNodeKind::Opacity { opacity, source } => self.unit(opacity) <= 0.0 || self.is_transparent_node(source),
            _ => false,
        }
    }

    /// True when compositing a completely transparent source (`alpha == 0`) with `mode` leaves
    /// the destination pixels unchanged.
    fn transparent_source_is_identity(mode: BitmapBlendingMode) -> bool {
        matches!(
            mode,
            BitmapBlendingMode::SourceOver
                | BitmapBlendingMode::DestinationOver
                | BitmapBlendingMode::SourceAtop
                | BitmapBlendingMode::DestinationOut
                | BitmapBlendingMode::Xor
                | BitmapBlendingMode::Plus
                | BitmapBlendingMode::Screen
                | BitmapBlendingMode::Overlay
                | BitmapBlendingMode::Darken
                | BitmapBlendingMode::Lighten
                | BitmapBlendingMode::ColorDodge
                | BitmapBlendingMode::ColorBurn
                | BitmapBlendingMode::HardLight
                | BitmapBlendingMode::SoftLight
                | BitmapBlendingMode::Difference
                | BitmapBlendingMode::Exclusion
                | BitmapBlendingMode::Multiply
                | BitmapBlendingMode::Hue
                | BitmapBlendingMode::Saturation
                | BitmapBlendingMode::Color
                | BitmapBlendingMode::Luminosity
        )
    }

    /// Pushes a blur of `radius` when the canvas has effects; returns
    /// whether it was pushed (the matching `pop_blur` is called with the
    /// same answer).
    fn push_blur(canvas: &mut dyn IDrawingContextImpl, rect: Rect, radius: f64) -> bool {
        if radius <= 0.0 {
            return false;
        }
        match canvas.as_drawing_context_impl_with_effects() {
            Some(effects) => {
                effects.push_effect(Some(rect), &ImmutableBlurEffect::new(radius));
                true
            }
            // Deviation (winui-composition.md): a drawing context without
            // effects draws the source unblurred.
            None => false,
        }
    }

    fn pop_blur(canvas: &mut dyn IDrawingContextImpl, pushed: bool) {
        if pushed {
            if let Some(effects) = canvas.as_drawing_context_impl_with_effects() {
                effects.pop_effect();
            }
        }
    }

    /// Whether a blur of `radius` is pushed on `canvas` (the same answer as
    /// `push_blur` gives).
    fn blur_is_pushed(canvas: &mut dyn IDrawingContextImpl, radius: f64) -> bool {
        radius > 0.0 && canvas.as_drawing_context_impl_with_effects().is_some()
    }

    /// Paints `node` over `rect` with `opacity` (nothing at 0).
    fn paint_node_with_opacity(&self, node: &EffectNode, canvas: &mut dyn IDrawingContextImpl, rect: Rect, opacity: f64) {
        if opacity <= 0.0 {
            return;
        }
        if opacity < 1.0 {
            canvas.push_opacity(opacity, Some(rect));
        }
        self.paint_node(node, canvas, rect);
        if opacity < 1.0 {
            canvas.pop_opacity();
        }
    }

    /// The reach of a blur of `radius` beyond its area: how far a blur that
    /// reads its source beyond the area (the `Hard` border mode) reads it.
    fn blur_reach(radius: f64) -> f64 {
        if radius <= 0.0 {
            return 0.0;
        }
        let blur = ImmutableBlurEffect::new(radius);
        let padding = EffectExtensions::get_effect_output_padding(Some(&blur as &dyn IEffect));
        padding.left.max(padding.top).max(padding.right).max(padding.bottom)
    }

    /// The current matrix of a colour matrix node.
    fn matrix(&self, matrix: &EffectMatrix) -> ColorMatrix {
        match matrix {
            EffectMatrix::Fixed(matrix) => *matrix,
            EffectMatrix::Saturation(saturation) => ColorMatrix::saturation(self.scalar(saturation) as f32),
            EffectMatrix::Tint(color) => {
                let color = self.color(color);
                ColorMatrix::tint([color.r, color.g, color.b, color.a].map(|channel| channel as f32 / 255.0))
            }
            EffectMatrix::Sepia(intensity) => ColorMatrix::sepia(self.scalar(intensity) as f32),
            EffectMatrix::LinearTransfer { slopes, offsets, disabled } => {
                let mut scale = [1.0f32; 4];
                let mut offset = [0.0f32; 4];
                for channel in 0..4 {
                    if !disabled[channel] {
                        scale[channel] = self.scalar(&slopes[channel]) as f32;
                        offset[channel] = self.scalar(&offsets[channel]) as f32;
                    }
                }
                ColorMatrix::scale_and_offset(scale, offset)
            }
        }
    }

    /// The colour of a colour source node (premultiplied channels, 0 to 1).
    fn node_color(&self, node: &EffectNode) -> [f32; 4] {
        let EffectNodeKind::ColorSource(color) = &node.kind else { return [0.0; 4] };
        let color = self.color(color);
        let alpha = color.a as f32 / 255.0;
        [color.r as f32 / 255.0 * alpha, color.g as f32 / 255.0 * alpha, color.b as f32 / 255.0 * alpha, alpha]
    }

    /// The colour matrix (applied to premultiplied colours as they are) an arithmetic composite
    /// of an image and a colour is: `image * (k1 c + k_image) + (k_color c + k4)`.
    fn arithmetic_matrix(
        &self,
        multiply: &EffectScalar,
        source1: &EffectScalar,
        source2: &EffectScalar,
        offset: &EffectScalar,
        image_is_source1: bool,
        color: &EffectNode,
    ) -> ColorMatrix {
        let c = self.node_color(color);
        let k1 = self.scalar(multiply) as f32;
        let (k_image, k_color) = if image_is_source1 {
            (self.scalar(source1) as f32, self.scalar(source2) as f32)
        } else {
            (self.scalar(source2) as f32, self.scalar(source1) as f32)
        };
        let k4 = self.scalar(offset) as f32;
        ColorMatrix::scale_and_offset(c.map(|c| k1 * c + k_image), c.map(|c| k_color * c + k4))
    }

    /// Pushes a blend layer when the canvas has them; returns whether it did.
    fn push_blend(canvas: &mut dyn IDrawingContextImpl, rect: Rect, mode: BitmapBlendingMode) -> bool {
        match canvas.as_drawing_context_impl_with_layer_effects() {
            Some(layers) => {
                layers.push_blend_layer(rect, mode);
                true
            }
            // Deviation (winui-materials.md): without the layers of the
            // drawing context the foreground is drawn source-over.
            None => false,
        }
    }

    fn pop_blend(canvas: &mut dyn IDrawingContextImpl, pushed: bool) {
        if pushed {
            if let Some(layers) = canvas.as_drawing_context_impl_with_layer_effects() {
                layers.pop_blend_layer();
            }
        }
    }

    /// Pushes a colour matrix layer when the canvas has them and the matrix
    /// changes something; returns whether it did.
    fn push_matrix(canvas: &mut dyn IDrawingContextImpl, rect: Rect, matrix: &ColorMatrix, alpha_mode: ColorMatrixAlphaMode) -> bool {
        if matrix.is_identity() {
            return false;
        }
        match canvas.as_drawing_context_impl_with_layer_effects() {
            Some(layers) => {
                layers.push_color_matrix_layer(rect, matrix, alpha_mode);
                true
            }
            // Deviation (winui-materials.md): without the layers of the
            // drawing context the source is drawn unchanged.
            None => false,
        }
    }

    fn pop_matrix(canvas: &mut dyn IDrawingContextImpl, pushed: bool) {
        if pushed {
            if let Some(layers) = canvas.as_drawing_context_impl_with_layer_effects() {
                layers.pop_color_matrix_layer();
            }
        }
    }

    /// The current convolution of a convolution node; `None` when it has no
    /// kernel the drawing contexts take (the loader checks its size).
    #[allow(clippy::too_many_arguments)]
    fn convolution(
        &self,
        kernel_width: u32,
        kernel_height: u32,
        kernel: &[EffectScalar],
        divisor: &EffectScalar,
        bias: &EffectScalar,
        clamp_edges: bool,
        preserve_alpha: bool,
    ) -> Option<crate::media::ConvolveMatrix> {
        let elements: Vec<f32> = kernel.iter().map(|element| self.scalar(element) as f32).collect();
        let mut convolution = crate::media::ConvolveMatrix::new(kernel_width, kernel_height, &elements)?;
        convolution.divisor = self.scalar(divisor) as f32;
        convolution.bias = self.scalar(bias) as f32;
        convolution.clamp_edges = clamp_edges;
        convolution.preserve_alpha = preserve_alpha;
        Some(convolution)
    }

    /// Pushes a convolution layer when the canvas has the layers and the
    /// node has a kernel; returns whether it did.
    fn push_convolution(
        canvas: &mut dyn IDrawingContextImpl,
        rect: Rect,
        convolution: Option<&crate::media::ConvolveMatrix>,
    ) -> bool {
        let Some(convolution) = convolution else { return false };
        match canvas.as_drawing_context_impl_with_layer_effects() {
            Some(layers) => {
                layers.push_convolve_matrix_layer(rect, convolution);
                true
            }
            // Deviation (winui-composition.md): without the layers of the
            // drawing context the source is drawn unchanged.
            None => false,
        }
    }

    fn pop_convolution(canvas: &mut dyn IDrawingContextImpl, pushed: bool) {
        if pushed {
            if let Some(layers) = canvas.as_drawing_context_impl_with_layer_effects() {
                layers.pop_convolve_matrix_layer();
            }
        }
    }

    /// Paints `node` over `rect`.
    fn paint_node(&self, node: &EffectNode, canvas: &mut dyn IDrawingContextImpl, rect: Rect) {
        self.paint_node_isolated(node, canvas, rect, false);
    }

    /// A fresh transparent layer already isolates its first graph node from
    /// the destination. Reuse it for composites/masks instead of nesting an
    /// identical isolation layer. Later siblings must preserve their backdrop.
    fn paint_node_isolated(&self, node: &EffectNode, canvas: &mut dyn IDrawingContextImpl, rect: Rect, isolated: bool) {
        match &node.kind {
            EffectNodeKind::Parameter(name) => self.host.paint_source(name, canvas, rect),
            EffectNodeKind::GaussianBlur { amount, hard, source } => {
                let radius = self.blur_radius(amount);
                if *hard && Self::blur_is_pushed(canvas, radius) {
                    // The `Hard` border mode: the blur reads its source beyond
                    // the area, so its edges do not fade; its output is cut
                    // to the area.
                    let reach = Self::blur_reach(radius);
                    let wide = rect.inflate(reach);
                    canvas.push_clip(rect);
                    let pushed = Self::push_blur(canvas, wide, radius);
                    self.paint_node(source, canvas, wide);
                    Self::pop_blur(canvas, pushed);
                    canvas.pop_clip();
                } else {
                    let pushed = Self::push_blur(canvas, rect, radius);
                    self.paint_node(source, canvas, rect);
                    Self::pop_blur(canvas, pushed);
                }
            }
            EffectNodeKind::Opacity { opacity, source } => {
                self.paint_node_with_opacity(source, canvas, rect, self.unit(opacity));
            }
            EffectNodeKind::CrossFade { weight, source1, source2 } => {
                // `source1 * (1 - weight) + source2 * weight` (premultiplied):
                // the second source is added to the first in a layer of their
                // own. Without blend layers the second is drawn over the first.
                let weight = self.unit(weight);
                if weight <= 0.0 || weight >= 1.0 {
                    self.paint_node_with_opacity(source1, canvas, rect, 1.0 - weight);
                    self.paint_node_with_opacity(source2, canvas, rect, weight);
                    return;
                }
                canvas.push_layer(rect);
                self.paint_node_with_opacity(source1, canvas, rect, 1.0 - weight);
                let pushed = Self::push_blend(canvas, rect, BitmapBlendingMode::Plus);
                self.paint_node_with_opacity(source2, canvas, rect, weight);
                Self::pop_blend(canvas, pushed);
                canvas.pop_layer();
            }
            EffectNodeKind::Composite { mode, sources } => {
                if *mode == BitmapBlendingMode::SourceOver {
                    for (index, source) in sources.iter().enumerate() {
                        self.paint_node_isolated(source, canvas, rect, isolated && index == 0);
                    }
                    return;
                }
                // Each source composed onto what the sources before it made,
                // in a layer of their own.
                if !isolated { canvas.push_layer(rect); }
                for (index, source) in sources.iter().enumerate() {
                    let pushed = index > 0 && Self::push_blend(canvas, rect, *mode);
                    self.paint_node_isolated(source, canvas, rect, index == 0 || pushed);
                    Self::pop_blend(canvas, pushed);
                }
                if !isolated { canvas.pop_layer(); }
            }
            EffectNodeKind::ColorSource(color) => {
                let color = self.color(color);
                if color.a > 0 {
                    let brush = ImmutableSolidColorBrush::new(color);
                    canvas.draw_rectangle(Some(&brush), None, RoundedRect::from_rect(rect), &BoxShadows::default());
                }
            }
            EffectNodeKind::Blend { mode, background, foreground } => {
                // Skip isolating and running a blend pass when the foreground is completely
                // transparent (for example WinUI light-theme AcrylicBrush with TintOpacity = 0):
                // all W3C blend modes leave the background unchanged when source alpha is zero.
                if self.is_transparent_node(foreground) && Self::transparent_source_is_identity(*mode) {
                    self.paint_node_isolated(background, canvas, rect, isolated);
                    return;
                }
                // The background and the foreground mixed in a layer of their
                // own, which is drawn source-over.
                if !isolated { canvas.push_layer(rect); }
                self.paint_node_isolated(background, canvas, rect, true);
                let pushed = Self::push_blend(canvas, rect, *mode);
                self.paint_node_isolated(foreground, canvas, rect, pushed);
                Self::pop_blend(canvas, pushed);
                if !isolated { canvas.pop_layer(); }
            }
            EffectNodeKind::ColorMatrix { matrix, alpha_mode, source } => {
                let matrix = self.matrix(matrix);
                let pushed = Self::push_matrix(canvas, rect, &matrix, *alpha_mode);
                self.paint_node_isolated(source, canvas, rect, isolated || pushed);
                Self::pop_matrix(canvas, pushed);
            }
            EffectNodeKind::AlphaMask { source, mask } => {
                if !isolated { canvas.push_layer(rect); }
                self.paint_node_isolated(source, canvas, rect, true);
                let pushed = Self::push_blend(canvas, rect, BitmapBlendingMode::DestinationIn);
                if pushed {
                    self.paint_node_isolated(mask, canvas, rect, true);
                }
                Self::pop_blend(canvas, pushed);
                if !isolated { canvas.pop_layer(); }
            }
            EffectNodeKind::Border { tile, source } => {
                let tiled = match &source.kind {
                    EffectNodeKind::Parameter(name) if *tile => self.host.paint_tiled_source(name, canvas, rect),
                    _ => false,
                };
                if !tiled {
                    self.paint_node(source, canvas, rect);
                }
            }
            EffectNodeKind::ArithmeticWithColor { multiply, source1, source2, offset, image_is_source1, image, color } => {
                let matrix = self.arithmetic_matrix(multiply, source1, source2, offset, *image_is_source1, color);
                let pushed = Self::push_matrix(canvas, rect, &matrix, ColorMatrixAlphaMode::Straight);
                self.paint_node_isolated(image, canvas, rect, isolated || pushed);
                Self::pop_matrix(canvas, pushed);
            }
            EffectNodeKind::Shadow { amount, color, source } => {
                let radius = self.blur_radius(amount);
                let matrix = shadow_matrix(self.color(color));
                let blurred = Self::push_blur(canvas, rect, radius);
                let colored = Self::push_matrix(canvas, rect, &matrix, ColorMatrixAlphaMode::Premultiplied);
                self.paint_node(source, canvas, rect);
                Self::pop_matrix(canvas, colored);
                Self::pop_blur(canvas, blurred);
            }
            EffectNodeKind::Pixels { op, sources } => self.paint_pixels(op, sources, canvas, rect),
            EffectNodeKind::ConvolveMatrix {
                kernel_width,
                kernel_height,
                kernel,
                divisor,
                bias,
                clamp_edges,
                preserve_alpha,
                source,
            } => {
                let convolution = self.convolution(
                    *kernel_width,
                    *kernel_height,
                    kernel,
                    divisor,
                    bias,
                    *clamp_edges,
                    *preserve_alpha,
                );
                let pushed = Self::push_convolution(canvas, rect, convolution.as_ref());
                self.paint_node(source, canvas, rect);
                Self::pop_convolution(canvas, pushed);
            }
            EffectNodeKind::SceneLighting { ambient, diffuse, specular, shine } => {
                let material = crate::server::LightingMaterial {
                    ambient: self.scalar(ambient),
                    diffuse: self.scalar(diffuse),
                    specular: self.scalar(specular),
                    shine: self.scalar(shine),
                };
                crate::server::paint_scene_lighting(canvas, rect, &material);
            }
        }
    }

    /// Draws `node` over `rect` into a bitmap of its own at the resolution of
    /// `canvas` and returns its premultiplied RGBA pixels, or `None` when the
    /// compositor has no render interface.
    fn render_node_pixels(&self, node: &EffectNode, canvas: &dyn IDrawingContextImpl, rect: Rect, size: PixelSize) -> Option<Vec<u8>> {
        let compositor = self.host.pixel_compositor()?;
        let transform = Matrix::create_translation(-rect.x, -rect.y)
            * Matrix::create_scale(size.width as f64 / rect.width, size.height as f64 / rect.height);
        let _ = canvas;
        compositor.render_interface().with_platform_render_interface(|render_interface| {
            let bitmap = render_interface.create_render_target_bitmap(size, Vector::new(96.0, 96.0));
            {
                let mut context = bitmap.create_drawing_context();
                context.set_transform(transform);
                self.paint_node(node, &mut *context, rect);
                context.dispose();
            }
            let framebuffer = bitmap.lock();
            let (width, height) = (size.width as usize, size.height as usize);
            let row_bytes = framebuffer.row_bytes() as usize;
            let bgra = framebuffer.format() == PixelFormat::BGRA8888;
            let premultiplied = framebuffer.alpha_format() != AlphaFormat::Unpremul;
            let mut rgba = vec![0u8; width * height * 4];
            framebuffer.with_data(&mut |data| {
                for y in 0..height {
                    for x in 0..width {
                        let at = y * row_bytes + x * 4;
                        let Some(pixel) = data.get(at..at + 4) else { continue };
                        let (mut r, mut g, mut b, a) =
                            if bgra { (pixel[2], pixel[1], pixel[0], pixel[3]) } else { (pixel[0], pixel[1], pixel[2], pixel[3]) };
                        if !premultiplied {
                            let scale = |c: u8| ((u32::from(c) * u32::from(a) + 127) / 255) as u8;
                            (r, g, b) = (scale(r), scale(g), scale(b));
                        }
                        rgba[(y * width + x) * 4..(y * width + x) * 4 + 4].copy_from_slice(&[r, g, b, a]);
                    }
                }
            });
            framebuffer.dispose();
            rgba
        })
    }

    /// Paints an operation on the pixels of `sources`: each source is drawn
    /// apart into a bitmap at the resolution of `canvas` (at most 4096
    /// pixels a side), the pixels are combined, and the result is drawn over
    /// `rect`. Nothing is drawn without a render interface.
    fn paint_pixels(&self, op: &PixelOp, sources: &[EffectNode], canvas: &mut dyn IDrawingContextImpl, rect: Rect) {
        if sources.is_empty() || is_empty(&rect) {
            return;
        }
        let transform = canvas.transform();
        let scale_x = (transform.m11 * transform.m11 + transform.m12 * transform.m12).sqrt().max(1e-6);
        let scale_y = (transform.m21 * transform.m21 + transform.m22 * transform.m22).sqrt().max(1e-6);
        let size = PixelSize::new(
            ((rect.width * scale_x).ceil() as i32).clamp(1, 4096),
            ((rect.height * scale_y).ceil() as i32).clamp(1, 4096),
        );
        // A blend and an arithmetic composite have two sources.
        let count = if matches!(op, PixelOp::MaskInvert) { sources.len() } else { sources.len().min(2) };
        // The operation done by the drawing context (on the GPU) on the
        // sources drawn one after the other, without bitmaps.
        let operation = match op {
            PixelOp::Blend(mode) => PixelOperation::Blend { mode: *mode, noise_grid: rect, noise_size: size },
            PixelOp::Arithmetic { multiply, source1, source2, offset } => PixelOperation::Arithmetic {
                k: [self.scalar(multiply), self.scalar(source1), self.scalar(source2), self.scalar(offset)].map(|k| k as f32),
            },
            PixelOp::MaskInvert => PixelOperation::MaskInvert,
        };
        if canvas
            .as_drawing_context_impl_with_layer_effects()
            .is_some_and(|layers| layers.push_pixel_operation(rect, &operation))
        {
            for (index, source) in sources[..count].iter().enumerate() {
                if index > 0 {
                    if let Some(layers) = canvas.as_drawing_context_impl_with_layer_effects() {
                        layers.next_pixel_operation_source();
                    }
                }
                self.paint_node(source, canvas, rect);
            }
            if let Some(layers) = canvas.as_drawing_context_impl_with_layer_effects() {
                layers.pop_pixel_operation();
            }
            return;
        }
        // The CPU path: each source drawn into a bitmap of its own, the pixels
        // read back and combined here, the result drawn as a bitmap.
        let mut images = Vec::with_capacity(sources.len());
        for source in sources {
            match self.render_node_pixels(source, canvas, rect, size) {
                Some(pixels) => images.push(pixels),
                None => return,
            }
        }
        let mut images = images.into_iter();
        let Some(mut result) = images.next() else { return };
        let width = size.width as usize;
        for other in images.take(count.saturating_sub(1)) {
            operation.apply_to_premultiplied_rgba8(&mut result, &other, width);
        }
        let Some(compositor) = self.host.pixel_compositor() else { return };
        let bitmap = compositor.render_interface().with_platform_render_interface(|render_interface| {
            render_interface.load_bitmap_from_pixels(
                PixelFormats::RGBA8888,
                AlphaFormat::Premul,
                &result,
                size,
                Vector::new(96.0, 96.0),
                size.width * 4,
            )
        });
        if let Some(bitmap) = bitmap {
            let source = Rect::new(0.0, 0.0, size.width as f64, size.height as f64);
            canvas.draw_bitmap(&*bitmap, 1.0, source, rect);
        }
    }

    /// One side of the drawing of `node` around the composed layer, which is
    /// at `path` (the indices of the inputs) below `node`.
    fn paint_around_layer(
        &self,
        node: &EffectNode,
        path: &[usize],
        canvas: &mut dyn IDrawingContextImpl,
        rect: Rect,
        phase: LayerPhase,
    ) {
        let Some((&index, rest)) = path.split_first() else {
            // The source parameter of the layer: the children of the visual
            // are drawn here by the render walk.
            return;
        };
        let before = phase == LayerPhase::Before;
        let has_layers = canvas.as_drawing_context_impl_with_layer_effects().is_some();
        match &node.kind {
            EffectNodeKind::Parameter(_) | EffectNodeKind::ColorSource(_) | EffectNodeKind::SceneLighting { .. } => {}
            EffectNodeKind::GaussianBlur { amount, source, .. } => {
                let radius = self.blur_radius(amount);
                match phase {
                    LayerPhase::Before => {
                        Self::push_blur(canvas, rect, radius);
                        self.paint_around_layer(source, rest, canvas, rect, phase);
                    }
                    LayerPhase::After => {
                        self.paint_around_layer(source, rest, canvas, rect, phase);
                        let pushed = Self::blur_is_pushed(canvas, radius);
                        Self::pop_blur(canvas, pushed);
                    }
                }
            }
            EffectNodeKind::Opacity { opacity, source } => {
                let opacity = self.unit(opacity);
                self.wrap_layer_in_opacity(source, rest, canvas, rect, phase, opacity);
            }
            EffectNodeKind::CrossFade { weight, source1, source2 } => {
                let weight = self.unit(weight);
                if index == 0 {
                    self.wrap_layer_in_opacity(source1, rest, canvas, rect, phase, 1.0 - weight);
                    if phase == LayerPhase::After {
                        self.paint_node_with_opacity(source2, canvas, rect, weight);
                    }
                } else {
                    if phase == LayerPhase::Before {
                        self.paint_node_with_opacity(source1, canvas, rect, 1.0 - weight);
                    }
                    self.wrap_layer_in_opacity(source2, rest, canvas, rect, phase, weight);
                }
            }
            EffectNodeKind::Composite { .. } if shadow_under_layer(node, path).is_some() => {
                // The shadow of the layer under the layer itself: the drop
                // shadow effect of the drawing context around the layer, which
                // draws both from the one layer (a glow, #455).
                let Some((amount, color)) = shadow_under_layer(node, path) else { return };
                let Some(effects) = canvas.as_drawing_context_impl_with_effects() else { return };
                match phase {
                    LayerPhase::Before => {
                        let (radius, color) = (self.blur_radius(amount), self.color(color));
                        effects.push_effect(Some(rect), &ImmutableDropShadowEffect::new(0.0, 0.0, radius, color, 1.0));
                    }
                    LayerPhase::After => effects.pop_effect(),
                }
            }
            EffectNodeKind::Composite { mode, sources } => {
                let Some(layer) = sources.get(index) else { return };
                let blended = *mode != BitmapBlendingMode::SourceOver && has_layers;
                if before {
                    if blended {
                        canvas.push_layer(rect);
                    }
                    for (position, source) in sources[..index].iter().enumerate() {
                        let pushed = blended && position > 0 && Self::push_blend(canvas, rect, *mode);
                        self.paint_node(source, canvas, rect);
                        Self::pop_blend(canvas, pushed);
                    }
                    if blended && index > 0 {
                        Self::push_blend(canvas, rect, *mode);
                    }
                    self.paint_around_layer(layer, rest, canvas, rect, phase);
                } else {
                    self.paint_around_layer(layer, rest, canvas, rect, phase);
                    Self::pop_blend(canvas, blended && index > 0);
                    for source in &sources[index + 1..] {
                        let pushed = blended && Self::push_blend(canvas, rect, *mode);
                        self.paint_node(source, canvas, rect);
                        Self::pop_blend(canvas, pushed);
                    }
                    if blended {
                        canvas.pop_layer();
                    }
                }
            }
            EffectNodeKind::Blend { mode, background, foreground } => {
                if index == 0 {
                    // The layer is the background.
                    if before {
                        canvas.push_layer(rect);
                        self.paint_around_layer(background, rest, canvas, rect, phase);
                    } else {
                        self.paint_around_layer(background, rest, canvas, rect, phase);
                        let pushed = Self::push_blend(canvas, rect, *mode);
                        self.paint_node(foreground, canvas, rect);
                        Self::pop_blend(canvas, pushed);
                        canvas.pop_layer();
                    }
                } else if before {
                    // The layer is the foreground.
                    canvas.push_layer(rect);
                    self.paint_node(background, canvas, rect);
                    Self::push_blend(canvas, rect, *mode);
                    self.paint_around_layer(foreground, rest, canvas, rect, phase);
                } else {
                    self.paint_around_layer(foreground, rest, canvas, rect, phase);
                    Self::pop_blend(canvas, has_layers);
                    canvas.pop_layer();
                }
            }
            EffectNodeKind::ColorMatrix { matrix, alpha_mode, source } => {
                let matrix = self.matrix(matrix);
                if before {
                    Self::push_matrix(canvas, rect, &matrix, *alpha_mode);
                    self.paint_around_layer(source, rest, canvas, rect, phase);
                } else {
                    self.paint_around_layer(source, rest, canvas, rect, phase);
                    Self::pop_matrix(canvas, has_layers && !matrix.is_identity());
                }
            }
            EffectNodeKind::ArithmeticWithColor { multiply, source1, source2, offset, image_is_source1, image, color } => {
                let image_index = if *image_is_source1 { 0 } else { 1 };
                if index != image_index {
                    // The layer is the colour: not an image.
                    return;
                }
                let matrix = self.arithmetic_matrix(multiply, source1, source2, offset, *image_is_source1, color);
                if before {
                    Self::push_matrix(canvas, rect, &matrix, ColorMatrixAlphaMode::Straight);
                    self.paint_around_layer(image, rest, canvas, rect, phase);
                } else {
                    self.paint_around_layer(image, rest, canvas, rect, phase);
                    Self::pop_matrix(canvas, has_layers && !matrix.is_identity());
                }
            }
            EffectNodeKind::AlphaMask { source, mask } => {
                if index == 0 {
                    // The layer is the source.
                    if before {
                        canvas.push_layer(rect);
                        self.paint_around_layer(source, rest, canvas, rect, phase);
                    } else {
                        self.paint_around_layer(source, rest, canvas, rect, phase);
                        let pushed = Self::push_blend(canvas, rect, BitmapBlendingMode::DestinationIn);
                        if pushed {
                            self.paint_node(mask, canvas, rect);
                        }
                        Self::pop_blend(canvas, pushed);
                        canvas.pop_layer();
                    }
                } else if before {
                    // The layer is the mask.
                    canvas.push_layer(rect);
                    self.paint_node(source, canvas, rect);
                    Self::push_blend(canvas, rect, BitmapBlendingMode::DestinationIn);
                    self.paint_around_layer(mask, rest, canvas, rect, phase);
                } else {
                    self.paint_around_layer(mask, rest, canvas, rect, phase);
                    Self::pop_blend(canvas, has_layers);
                    canvas.pop_layer();
                }
            }
            EffectNodeKind::Border { source, .. } => {
                self.paint_around_layer(source, rest, canvas, rect, phase);
            }
            EffectNodeKind::ConvolveMatrix {
                kernel_width,
                kernel_height,
                kernel,
                divisor,
                bias,
                clamp_edges,
                preserve_alpha,
                source,
            } => {
                // The kernel has the size the loader checked: the answer of
                // the push is the same on both sides of the layer.
                let convolution = self.convolution(
                    *kernel_width,
                    *kernel_height,
                    kernel,
                    divisor,
                    bias,
                    *clamp_edges,
                    *preserve_alpha,
                );
                if before {
                    Self::push_convolution(canvas, rect, convolution.as_ref());
                    self.paint_around_layer(source, rest, canvas, rect, phase);
                } else {
                    self.paint_around_layer(source, rest, canvas, rect, phase);
                    Self::pop_convolution(canvas, has_layers && convolution.is_some());
                }
            }
            EffectNodeKind::Shadow { amount, color, source } => {
                let radius = self.blur_radius(amount);
                let matrix = shadow_matrix(self.color(color));
                if before {
                    Self::push_blur(canvas, rect, radius);
                    Self::push_matrix(canvas, rect, &matrix, ColorMatrixAlphaMode::Premultiplied);
                    self.paint_around_layer(source, rest, canvas, rect, phase);
                } else {
                    self.paint_around_layer(source, rest, canvas, rect, phase);
                    Self::pop_matrix(canvas, has_layers && !matrix.is_identity());
                    let pushed = Self::blur_is_pushed(canvas, radius);
                    Self::pop_blur(canvas, pushed);
                }
            }
            // Deviation (winui-materials.md): the children of a layer visual
            // are drawn by the render walk, not into a bitmap of their own,
            // so an operation on their pixels draws them unchanged.
            EffectNodeKind::Pixels { sources, .. } => {
                if let Some(layer) = sources.get(index) {
                    self.paint_around_layer(layer, rest, canvas, rect, phase);
                }
            }
        }
    }

    /// One side of an opacity around the input of a node that leads to the
    /// layer.
    fn wrap_layer_in_opacity(
        &self,
        source: &EffectNode,
        rest: &[usize],
        canvas: &mut dyn IDrawingContextImpl,
        rect: Rect,
        phase: LayerPhase,
        opacity: f64,
    ) {
        match phase {
            LayerPhase::Before => {
                if opacity < 1.0 {
                    canvas.push_opacity(opacity.max(0.0), Some(rect));
                }
                self.paint_around_layer(source, rest, canvas, rect, phase);
            }
            LayerPhase::After => {
                self.paint_around_layer(source, rest, canvas, rect, phase);
                if opacity < 1.0 {
                    canvas.pop_opacity();
                }
            }
        }
    }

    /// Draws what is under the composed layer and pushes what wraps it, over
    /// `rect` (the bounds of the layer), for the graph `graph` whose first
    /// source parameter is the layer; [`pop_around_layer`](Self::pop_around_layer)
    /// is called after the layer with the same rectangle. A graph without a
    /// source parameter is drawn whole and the layer is not shown; a graph
    /// that was not loaded shows nothing.
    pub(crate) fn push_around_layer(&self, graph: &EffectGraph, canvas: &mut dyn IDrawingContextImpl, rect: Rect) {
        match (graph.root.as_ref(), graph.layer_path.as_deref()) {
            (Some(root), Some(path)) => self.paint_around_layer(root, path, canvas, rect, LayerPhase::Before),
            (root, _) => {
                if let Some(root) = root {
                    self.paint_node(root, canvas, rect);
                }
                // Nothing of the layer is shown.
                canvas.push_clip(Rect::new(rect.x, rect.y, 0.0, 0.0));
            }
        }
    }

    /// Pops what [`push_around_layer`](Self::push_around_layer) pushed and
    /// draws what is over the layer.
    pub(crate) fn pop_around_layer(&self, graph: &EffectGraph, canvas: &mut dyn IDrawingContextImpl, rect: Rect) {
        match (graph.root.as_ref(), graph.layer_path.as_deref()) {
            (Some(root), Some(path)) => self.paint_around_layer(root, path, canvas, rect, LayerPhase::After),
            _ => canvas.pop_clip(),
        }
    }

    /// How far the output of `graph` drawn around a layer extends beyond the
    /// layer: the padding of the blurs and shadows around it.
    pub(crate) fn layer_padding(&self, graph: &EffectGraph) -> Thickness {
        let mut padding = Thickness::default();
        let (Some(mut node), Some(path)) = (graph.root.as_ref(), graph.layer_path.as_deref()) else {
            return padding;
        };
        for &index in path {
            if let EffectNodeKind::GaussianBlur { amount, .. } | EffectNodeKind::Shadow { amount, .. } = &node.kind {
                let radius = self.blur_radius(amount);
                if radius > 0.0 {
                    let blur = ImmutableBlurEffect::new(radius);
                    padding = padding + EffectExtensions::get_effect_output_padding(Some(&blur as &dyn IEffect));
                }
            }
            match node.sources().get(index).copied() {
                Some(source) => node = source,
                None => break,
            }
        }
        padding
    }
}

impl_server_render_resource!(
    ServerCompositionEffectBrush,
    base,
    composition_property: ServerCompositionBrushProps::get_composition_property
);

impl ServerCompositionBrushHooks for ServerCompositionEffectBrush {}

impl IServerPaintedBrush for ServerCompositionEffectBrush {
    fn paint_composition_brush(&self, canvas: &mut dyn IDrawingContextImpl, rect: Rect) {
        self.paint(canvas, rect);
    }

    fn can_isolate_painted_brush(&self, _depth: usize) -> bool {
        self.can_paint_in_isolation()
    }
}

impl IServerObject for ServerCompositionEffectBrush {
    fn deserialize_changes_core(&self, reader: &mut BatchStreamReader<'_>, committed_at: Duration) {
        self.props.deserialize_changes_core(self, reader, committed_at);
        let Some(changes) = reader.read_value::<EffectBrushChanges>() else { return };
        let compositor = self.base.compositor();
        let resolve = |id: ServerObjectId| compositor.as_ref().and_then(|compositor| compositor.get_object(id));
        if let Some(id) = changes.properties {
            let properties = resolve(id).and_then(|set| set.into_any_rc().downcast::<ServerCompositionPropertySet>().ok());
            self.set_properties(properties);
        }
        if let Some(sources) = changes.sources {
            self.set_sources(sources.into_iter().map(|(name, id)| (name, id.and_then(resolve))).collect());
        }
        if let Some(portable_wgsl_graph) = changes.portable_wgsl_graph {
            *self.portable_wgsl_override.borrow_mut() = portable_wgsl_graph;
        }
    }

    fn values_invalidated(&self) {
        self.base.core().invalidated(self);
    }

    fn dispose(&self) {
        self.set_properties(None);
        self.set_sources(Vec::new());
        *self.portable_wgsl_override.borrow_mut() = None;
        self.wgsl_layer_stack.borrow_mut().clear();
        self.base.core().dispose();
    }

    fn as_render_resource(self: Rc<Self>) -> Option<Rc<dyn IServerRenderResource>> {
        Some(self)
    }

    fn as_painted_brush(&self) -> Option<&dyn IServerPaintedBrush> {
        Some(self)
    }

    fn as_animated(self: Rc<Self>) -> Option<Rc<dyn IAnimatedServerObject>> {
        Some(self)
    }

    fn get_props(&self, type_id: TypeId) -> Option<&dyn Any> {
        self.props.find_props(type_id)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn into_any_rc(self: Rc<Self>) -> Rc<dyn Any> {
        self
    }
}

/// The server-side counterpart of a
/// [`CompositionBackdropBrush`](super::CompositionBackdropBrush): it paints
/// what was drawn under the visual that paints it, drawn again by the
/// compositor ([`draw_backdrop`](crate::server::draw_backdrop),
/// winui-materials.md).
pub struct ServerCompositionBackdropBrush {
    base: ServerRenderResource,
    props: ServerCompositionBrushProps,
}

impl ServerCompositionBackdropBrush {
    /// Creates the brush, active.
    pub fn new(compositor: &Rc<ServerCompositor>) -> Rc<ServerCompositionBackdropBrush> {
        crate::drawing::install_painted_brush_hooks();
        let brush = Rc::new_cyclic(|this: &Weak<ServerCompositionBackdropBrush>| ServerCompositionBackdropBrush {
            base: ServerRenderResource::new(
                compositor,
                this.clone() as Weak<dyn IAnimatedServerObject>,
                this.clone() as Weak<dyn IServerRenderResource>,
            ),
            props: ServerCompositionBrushProps::new(),
        });
        brush.base.object().activate();
        brush
    }

    /// The properties of the generated `ServerCompositionBrush`.
    pub fn brush_props(&self) -> &ServerCompositionBrushProps {
        &self.props
    }

    /// Paints the backdrop of the visual being drawn over `rect`, with the
    /// opacity of the brush.
    pub fn paint(&self, canvas: &mut dyn IDrawingContextImpl, rect: Rect) {
        let opacity = self.props.opacity();
        if opacity <= 0.0 {
            return;
        }
        if opacity < 1.0 {
            canvas.push_opacity(opacity, Some(rect));
        }
        crate::server::draw_backdrop(canvas, rect);
        if opacity < 1.0 {
            canvas.pop_opacity();
        }
    }
}

impl_server_render_resource!(
    ServerCompositionBackdropBrush,
    base,
    composition_property: ServerCompositionBrushProps::get_composition_property
);

impl ServerCompositionBrushHooks for ServerCompositionBackdropBrush {}

impl IServerPaintedBrush for ServerCompositionBackdropBrush {
    fn paint_composition_brush(&self, canvas: &mut dyn IDrawingContextImpl, rect: Rect) {
        self.paint(canvas, rect);
    }
}

impl IServerObject for ServerCompositionBackdropBrush {
    fn deserialize_changes_core(&self, reader: &mut BatchStreamReader<'_>, committed_at: Duration) {
        self.props.deserialize_changes_core(self, reader, committed_at);
    }

    fn values_invalidated(&self) {
        self.base.core().invalidated(self);
    }

    fn dispose(&self) {
        self.base.core().dispose();
    }

    fn as_render_resource(self: Rc<Self>) -> Option<Rc<dyn IServerRenderResource>> {
        Some(self)
    }

    fn as_painted_brush(&self) -> Option<&dyn IServerPaintedBrush> {
        Some(self)
    }

    fn as_animated(self: Rc<Self>) -> Option<Rc<dyn IAnimatedServerObject>> {
        Some(self)
    }

    fn get_props(&self, type_id: TypeId) -> Option<&dyn Any> {
        self.props.find_props(type_id)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn into_any_rc(self: Rc<Self>) -> Rc<dyn Any> {
        self
    }
}

/// The server-side counterpart of a
/// [`CompositionHostBackdropBrush`](super::CompositionHostBackdropBrush):
/// what is behind the window. Over a window that the platform composes over
/// what is behind it (a transparency level other than none), the area of
/// the brush is made transparent, so that shows through; over an opaque
/// window the brush paints nothing.
pub struct ServerCompositionHostBackdropBrush {
    base: ServerRenderResource,
    props: ServerCompositionBrushProps,
}

impl ServerCompositionHostBackdropBrush {
    /// Creates the brush, active.
    pub fn new(compositor: &Rc<ServerCompositor>) -> Rc<ServerCompositionHostBackdropBrush> {
        crate::drawing::install_painted_brush_hooks();
        let brush = Rc::new_cyclic(|this: &Weak<ServerCompositionHostBackdropBrush>| ServerCompositionHostBackdropBrush {
            base: ServerRenderResource::new(
                compositor,
                this.clone() as Weak<dyn IAnimatedServerObject>,
                this.clone() as Weak<dyn IServerRenderResource>,
            ),
            props: ServerCompositionBrushProps::new(),
        });
        brush.base.object().activate();
        brush
    }

    /// The properties of the generated `ServerCompositionBrush`.
    pub fn brush_props(&self) -> &ServerCompositionBrushProps {
        &self.props
    }

    /// Makes `rect` transparent in a transparent window.
    pub fn paint(&self, canvas: &mut dyn IDrawingContextImpl, rect: Rect) {
        // It takes away what is behind it, down to what is behind the window.
        crate::server::note_shows_what_is_behind();
        let transparent = crate::server::painting_visual()
            .and_then(|visual| visual.root())
            .is_some_and(|target| target.transparency_level() != crate::CompositionTransparencyLevel::None);
        if !transparent || self.props.opacity() <= 0.0 {
            return;
        }
        canvas.push_clip(rect);
        if let Some(layers) = canvas.as_drawing_context_impl_with_layer_effects() {
            // A layer composed with `Source`: what it holds (nothing)
            // replaces what is under it.
            layers.push_blend_layer(rect, BitmapBlendingMode::Source);
            layers.pop_blend_layer();
        }
        canvas.pop_clip();
    }
}

impl_server_render_resource!(
    ServerCompositionHostBackdropBrush,
    base,
    composition_property: ServerCompositionBrushProps::get_composition_property
);

impl ServerCompositionBrushHooks for ServerCompositionHostBackdropBrush {}

impl IServerPaintedBrush for ServerCompositionHostBackdropBrush {
    fn paint_composition_brush(&self, canvas: &mut dyn IDrawingContextImpl, rect: Rect) {
        self.paint(canvas, rect);
    }
}

impl IServerObject for ServerCompositionHostBackdropBrush {
    fn deserialize_changes_core(&self, reader: &mut BatchStreamReader<'_>, committed_at: Duration) {
        self.props.deserialize_changes_core(self, reader, committed_at);
    }

    fn values_invalidated(&self) {
        self.base.core().invalidated(self);
    }

    fn dispose(&self) {
        self.base.core().dispose();
    }

    fn as_render_resource(self: Rc<Self>) -> Option<Rc<dyn IServerRenderResource>> {
        Some(self)
    }

    fn as_painted_brush(&self) -> Option<&dyn IServerPaintedBrush> {
        Some(self)
    }

    fn as_animated(self: Rc<Self>) -> Option<Rc<dyn IAnimatedServerObject>> {
        Some(self)
    }

    fn get_props(&self, type_id: TypeId) -> Option<&dyn Any> {
        self.props.find_props(type_id)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn into_any_rc(self: Rc<Self>) -> Rc<dyn Any> {
        self
    }
}

/// Paints `graph` over `rect` of `canvas` once, for the prewarm of the GPU
/// programs (`effects::register_effect_prewarm`, #437): with the values of
/// its description, its source parameters drawn as `stand_in` (nothing
/// without one), through the painting of the effect brushes, so that the
/// drawing context makes the draws, layers and filters a brush of the graph
/// makes. The brush made for it lives for the call only.
pub fn paint_effect_graph_for_prewarm(
    compositor: &Rc<ServerCompositor>,
    graph: Arc<EffectGraph>,
    stand_in: Option<Arc<SharedBitmapImpl>>,
    canvas: &mut dyn IDrawingContextImpl,
    rect: Rect,
) {
    if is_empty(&rect) {
        return;
    }
    if graph.around_content {
        // The graph of a custom effect (#455): around the image, as the
        // render walk draws it around the content of a visual.
        struct Prewarm(Option<Rc<ServerCompositor>>);
        impl EffectGraphHost for Prewarm {
            fn pixel_compositor(&self) -> Option<Rc<ServerCompositor>> {
                self.0.clone()
            }
        }
        let host = Prewarm(Some(compositor.clone()));
        let painter = EffectGraphPainter::new(&host);
        painter.push_around_layer(&graph, canvas, rect);
        if let Some(bitmap) = &stand_in {
            draw_stand_in(bitmap, canvas, rect);
        }
        painter.pop_around_layer(&graph, canvas, rect);
        return;
    }
    let brush = ServerCompositionEffectBrush::new(compositor, graph);
    *brush.stand_in.borrow_mut() = stand_in;
    if let Some(root) = brush.graph.root.as_ref() {
        brush.painter().paint_node(root, canvas, rect);
    }
    IServerObject::dispose(&*brush);
}

/// Draws a custom effect that is a runtime shader (#455, E4) once for the
/// prewarm of the GPU programs: pushed as an effect of the drawing context
/// around `stand_in` (nothing inside without one), as the render walk pushes
/// it around the content of a visual, so that the backend compiles its
/// program and makes the pipeline of the draw. A drawing context without
/// effects draws nothing.
pub(crate) fn paint_custom_effect_for_prewarm(
    effect: &crate::media::effects::ImmutableCustomEffect,
    stand_in: Option<Arc<SharedBitmapImpl>>,
    canvas: &mut dyn IDrawingContextImpl,
    rect: Rect,
) {
    if is_empty(&rect) {
        return;
    }
    let Some(effects) = canvas.as_drawing_context_impl_with_effects() else { return };
    effects.push_effect(Some(rect), effect);
    if let Some(bitmap) = &stand_in {
        draw_stand_in(bitmap, canvas, rect);
    }
    if let Some(effects) = canvas.as_drawing_context_impl_with_effects() {
        effects.pop_effect();
    }
}

/// Draws the image that stands in for a source parameter in the prewarm:
/// at its size from the top left of the area, as a surface brush draws a
/// tile of it.
fn draw_stand_in(bitmap: &Arc<SharedBitmapImpl>, canvas: &mut dyn IDrawingContextImpl, rect: Rect) {
    let size = bitmap.pixel_size().to_size_with_dpi_vector(bitmap.dpi());
    canvas.push_clip(rect);
    canvas.draw_bitmap(
        &**bitmap,
        1.0,
        Rect::from_size(bitmap.pixel_size().to_size(1.0)),
        Rect::new(rect.x, rect.y, size.width, size.height),
    );
    canvas.pop_clip();
}

/// The shadow of the composed layer drawn under the layer itself: a
/// source-over composite of a shadow of a source parameter and the same
/// parameter (the Win2D way of writing a drop shadow or a glow), with the
/// layer at `path` (the indices from `node`) inside the shadow. Its blur
/// amount and colour.
fn shadow_under_layer<'n>(node: &'n EffectNode, path: &[usize]) -> Option<(&'n EffectScalar, &'n EffectColor)> {
    let EffectNodeKind::Composite { mode: BitmapBlendingMode::SourceOver, sources } = &node.kind else { return None };
    if path != [0, 0] || sources.len() != 2 {
        return None;
    }
    let EffectNodeKind::Shadow { amount, color, source } = &sources[0].kind else { return None };
    match (&source.kind, &sources[1].kind) {
        (EffectNodeKind::Parameter(shadowed), EffectNodeKind::Parameter(over)) if shadowed == over => Some((amount, color)),
        _ => None,
    }
}

/// The colour matrix of a shadow (on un-premultiplied colours): the colour of the
/// shadow, with the alpha of the source times the alpha of the colour.
fn shadow_matrix(color: Color) -> ColorMatrix {
    let channel = |value: u8| f32::from(value) / 255.0;
    ColorMatrix::new([
        [0.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 0.0, channel(color.a)],
        [channel(color.r), channel(color.g), channel(color.b), 0.0],
    ])
}

#[cfg(test)]
use ferroui_rendering_contracts::platform::pixel_operations::{
    arithmetic_pixels, blend_pixels, mask_invert_pixels,
};

#[cfg(test)]
mod pixel_tests {
    use super::*;
    use crate::effects::BlendEffectMode;

    #[test]
    fn the_extra_blend_modes_follow_their_formulas() {
        let opaque = |r: u8, g: u8, b: u8| vec![r, g, b, 255];
        let mut back = opaque(200, 100, 50);
        blend_pixels(BlendEffectMode::Subtract, &mut back, &opaque(100, 150, 25), 1);
        assert_eq!(opaque(100, 0, 25), back);
        let mut back = opaque(200, 100, 50);
        blend_pixels(BlendEffectMode::LinearBurn, &mut back, &opaque(100, 255, 0), 1);
        assert_eq!(opaque(45, 100, 0), back);
        let mut back = opaque(100, 100, 100);
        blend_pixels(BlendEffectMode::HardMix, &mut back, &opaque(200, 100, 0), 1);
        assert_eq!(opaque(255, 0, 0), back);
        let mut back = opaque(10, 10, 10);
        blend_pixels(BlendEffectMode::LighterColor, &mut back, &opaque(200, 0, 0), 1);
        assert_eq!(opaque(200, 0, 0), back);
    }

    #[test]
    fn a_blend_over_transparency_is_the_foreground() {
        let mut back = vec![0, 0, 0, 0];
        blend_pixels(BlendEffectMode::Division, &mut back, &[100, 50, 0, 255], 1);
        assert_eq!(vec![100, 50, 0, 255], back);
    }

    #[test]
    fn the_arithmetic_composite_of_two_images() {
        let mut first = vec![255, 0, 128, 255];
        arithmetic_pixels([0.0, 0.5, 0.5, 0.0], &mut first, &[0, 255, 128, 255]);
        assert_eq!(vec![128, 128, 128, 255], first);
    }

    #[test]
    fn mask_invert_inverts_the_destination_under_the_source() {
        let mut destination = vec![255, 0, 64, 255, 255, 0, 64, 255];
        mask_invert_pixels(&mut destination, &[0, 0, 0, 255, 0, 0, 0, 0]);
        assert_eq!(vec![0, 255, 191, 255, 255, 0, 64, 255], destination);
    }

    #[test]
    fn evaluate_wgsl_uniforms_packs_premultiplied_color_source_vs_straight_tint() {
        use crate::effects::{ColorSourceEffect, CompositionEffectSourceParameter, GraphicsEffect, TintEffect};
        use crate::test_compositor::TestCompositor;

        let host = TestCompositor::new();
        let half_red = Color::from_argb(128, 255, 0, 0);
        let expected_a = 128.0_f32 / 255.0;

        // 1. ColorSource expects premultiplied RGBA
        let cs_effect: GraphicsEffect =
            ColorSourceEffect { name: "Fill".into(), color: half_red }.into();
        let cs_brush = host
            .compositor
            .create_effect_factory_with_properties(cs_effect, &["Fill.Color"])
            .create_brush();
        cs_brush.properties().insert_color("Fill.Color", half_red);
        host.run_jobs();
        let cs_server = host.server::<ServerCompositionEffectBrush>(cs_brush.server());
        let cs_compiled = cs_server.compiled_wgsl_graph().expect("compiled color source");
        let cs_uniforms = cs_server.evaluate_wgsl_pass_uniforms(&cs_compiled, Rect::new(0.0, 0.0, 100.0, 50.0));
        let binding = cs_compiled
            .passes
            .iter()
            .enumerate()
            .find_map(|(i, p)| {
                p.uniform_bindings
                    .iter()
                    .find(|b| b.name == "Fill.Color")
                    .map(|b| (i, b))
            })
            .expect("Fill.Color binding");
        assert!(binding.1.expects_premultiplied_color());
        let slice = &cs_uniforms[binding.0][binding.1.float_offset..binding.1.float_offset + 4];
        assert!((slice[0] - expected_a).abs() < 1e-4, "ColorSource R must be premultiplied: {slice:?}");
        assert!((slice[3] - expected_a).abs() < 1e-4, "ColorSource A mismatch: {slice:?}");

        // 2. Tint expects straight RGBA
        let tint_effect: GraphicsEffect = TintEffect {
            name: "Tint".into(),
            color: half_red,
            source: Some(CompositionEffectSourceParameter::new("Source").into()),
            ..Default::default()
        }
        .into();
        let tint_brush = host
            .compositor
            .create_effect_factory_with_properties(tint_effect, &["Tint.Color"])
            .create_brush();
        tint_brush.properties().insert_color("Tint.Color", half_red);
        host.run_jobs();
        let tint_server = host.server::<ServerCompositionEffectBrush>(tint_brush.server());
        let tint_compiled = tint_server.compiled_wgsl_graph().expect("compiled tint");
        let tint_uniforms = tint_server.evaluate_wgsl_pass_uniforms(&tint_compiled, Rect::new(0.0, 0.0, 100.0, 50.0));
        let t_binding = tint_compiled
            .passes
            .iter()
            .enumerate()
            .find_map(|(i, p)| {
                p.uniform_bindings
                    .iter()
                    .find(|b| b.name == "Tint.Color")
                    .map(|b| (i, b))
            })
            .expect("Tint.Color binding");
        assert!(!t_binding.1.expects_premultiplied_color());
        let t_slice = &tint_uniforms[t_binding.0][t_binding.1.float_offset..t_binding.1.float_offset + 4];
        assert!((t_slice[0] - 1.0).abs() < 1e-4, "Tint R must stay straight 1.0: {t_slice:?}");
        assert!((t_slice[3] - expected_a).abs() < 1e-4, "Tint A mismatch: {t_slice:?}");
    }

    #[test]
    fn collect_wgsl_source_bitmaps_never_shifts_slots_on_unbound_first_source() {
        use crate::effects::{CanvasComposite, CompositeEffect, CompositionEffectSourceParameter, GraphicsEffect};
        use crate::test_compositor::TestCompositor;

        let host = TestCompositor::new();
        let effect: GraphicsEffect = CompositeEffect {
            name: String::new(),
            mode: CanvasComposite::SourceOver,
            sources: vec![
                CompositionEffectSourceParameter::new("A").into(),
                CompositionEffectSourceParameter::new("B").into(),
            ],
        }
        .into();
        let brush = host.compositor.create_effect_factory(effect).create_brush();
        // Leave "A" unbound; bind only "B" to a backdrop brush.
        brush.set_source_parameter("B", Some((*host.compositor.create_backdrop_brush()).clone()));
        host.run_jobs();
        let server = host.server::<ServerCompositionEffectBrush>(brush.server());
        let compiled = server.compiled_wgsl_graph().expect("compiled");
        // Must return None (triggering EffectGraphPainter fallback) instead of silently shifting "B" into slot 0.
        assert!(server.collect_wgsl_source_bitmaps(&compiled, false).is_none());
    }

    #[test]
    fn system_backdrop_in_app_brush_wires_portable_wgsl_graph_to_server_brush() {
        use crate::system_backdrops::{
            in_app_brush, MicaKind, PlatformSystemBackdrop, PlatformSystemBackdropKind,
            SystemBackdropTheme,
        };
        use crate::test_compositor::TestCompositor;
        use crate::CompositionEffectBrush;

        let host = TestCompositor::new();
        let backdrop = PlatformSystemBackdrop {
            kind: PlatformSystemBackdropKind::Mica(MicaKind::Base),
            theme: SystemBackdropTheme::Dark,
            tint_color: Color::from_argb(255, 32, 32, 32),
            tint_opacity: 0.8,
            luminosity_opacity: 1.0,
            fallback_color: Color::from_argb(255, 32, 32, 32),
        };
        let brush = in_app_brush(&host.compositor, &backdrop);
        let effect_brush = CompositionEffectBrush::from_brush(&brush).expect("effect brush");
        let portable = effect_brush.portable_wgsl_graph().expect("portable wgsl attached");
        assert!(!portable.passes.is_empty());

        host.run_jobs();
        let server = host.server::<ServerCompositionEffectBrush>(effect_brush.server());
        let server_compiled = server.compiled_wgsl_graph().expect("server portable wgsl");
        assert_eq!(server_compiled.structural_hash, portable.structural_hash);
    }
}
