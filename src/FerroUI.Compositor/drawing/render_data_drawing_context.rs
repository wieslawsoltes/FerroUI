use super::render_data_resources::PenHandles;
use super::server_resource_helper_extensions::{
    brush_get_server, brush_render_resource, is_immutable_brush, is_immutable_pen, pen_get_client, pen_get_server,
    pen_render_resource,
};
use super::{
    CompositionRenderData, ICompositionRenderResource, IRenderDataGeometry, ImmediateRenderDataSceneBrushContent,
    RenderDataResource, RenderDataStream,
};
use crate::media::imaging::BitmapBlendingMode;
use crate::media::{
    BoxShadows, EffectExtensions, GlyphRun, IBrush, IEffect, IPen, ITileBrush, RenderOptions, TextOptions,
};
use crate::platform::{IGeometryImpl, IGlyphRunImpl, SharedBitmapImpl};
use crate::rendering::scene3d::Scene3DSnapshot;
use crate::rendering::scene_graph::ICustomDrawOperation;
use crate::resource_hooks::BrushCompositionExt;
use crate::utilities::{clear_items, RefCounted, ReleaseExcess};
use crate::{Compositor, FerroLocator, LocatorExtensions, Matrix, Point, Rect, RoundedRect};
use rustc_hash::FxHashSet;
use std::rc::Rc;
use std::sync::Arc;

#[derive(Clone, Copy, Default)]
struct PushEntry {
    emitted: bool,
    position_before: usize,
    position_after: usize,
    depth_before: i32,
}

/// A resource whose reference on the compositor is held by the render data
/// being recorded.
#[cfg(any(test, feature = "testing"))]
#[doc(hidden)]
pub enum RecordedResource {
    Brush(Rc<dyn IBrush>),
    Pen(Rc<dyn IPen>),
    /// Mutable geometry or other UI-layer render resource tracked through
    /// [`ICompositionRenderResource`].
    Custom(Rc<dyn ICompositionRenderResource>),
}

#[cfg(not(any(test, feature = "testing")))]
pub(crate) enum RecordedResource {
    Brush(Rc<dyn IBrush>),
    Pen(Rc<dyn IPen>),
    /// Mutable geometry or other UI-layer render resource tracked through
    /// [`ICompositionRenderResource`].
    Custom(Rc<dyn ICompositionRenderResource>),
}

impl RecordedResource {
    /// The identity of the resource.
    #[inline]
    #[doc(hidden)]
    pub fn identity(&self) -> (u8, usize) {
        match self {
            RecordedResource::Brush(brush) => (0, Rc::as_ptr(brush) as *const () as usize),
            RecordedResource::Pen(pen) => (1, Rc::as_ptr(pen) as *const () as usize),
            RecordedResource::Custom(resource) => (2, resource.resource_identity()),
        }
    }

    #[inline]
    pub(crate) fn with_resource<R>(&self, f: impl FnOnce(&dyn ICompositionRenderResource) -> R) -> Option<R> {
        match self {
            RecordedResource::Brush(brush) => brush_render_resource(&**brush).map(f),
            RecordedResource::Pen(pen) => pen_render_resource(&**pen).map(f),
            RecordedResource::Custom(resource) => Some(f(&**resource)),
        }
    }
}

/// What became of the recording of a visual
/// ([`RenderDataDrawingContext::get_render_results_for`]).
pub enum RecordedDrawing {
    /// What was recorded is the drawing the visual has: the recording was discarded.
    Same,
    /// The render data of the visual took the recording in place of the one it held.
    Updated,
    /// The recording is a new render data, registered for serialization; `None` if nothing
    /// was drawn.
    New(Option<Rc<CompositionRenderData>>),
}

/// The drawing context that records what is drawn into render data instead of
/// drawing it immediately.
///
/// With a compositor the result is a [`CompositionRenderData`] registered
/// for serialization to the server; without one the recorded stream refers
/// to the drawn objects directly and is replayed on the same thread.
///
/// Standalone hosts can call the inherent `draw_*` / `push_*` / `pop_scope`
/// methods directly without `ferroui-base::media::DrawingContext`.
pub struct RenderDataDrawingContext {
    compositor: Option<Rc<Compositor>>,
    stream: Option<RenderDataStream>,
    /// The emptied stream of a recording that was discarded, for the next recording (FerroUI
    /// addition, desktop-performance.md, section 9.28).
    spare_stream: Option<RenderDataStream>,
    /// Where the pen that was drawn with last is in the table of `stream`: an element draws its lines with one.
    last_pen: PenHandles,
    resources: Vec<RecordedResource>,
    resources_hash_set: FxHashSet<usize>,
    push_stack: Vec<PushEntry>,
    compositing_layers: Option<bool>,
}

impl RenderDataDrawingContext {
    pub fn new(compositor: Option<Rc<Compositor>>) -> Self {
        Self {
            compositor,
            stream: None,
            spare_stream: None,
            last_pen: PenHandles::NULL,
            resources: Vec::new(),
            resources_hash_set: FxHashSet::default(),
            push_stack: Vec::new(),
            compositing_layers: None,
        }
    }

    /// The compositor this context is recording for, if any.
    #[inline]
    pub fn compositor(&self) -> Option<&Rc<Compositor>> {
        self.compositor.as_ref()
    }

    /// The recording, and where the pen it was drawn with last is in its table. One that begins has none.
    fn recording(&mut self) -> (&mut RenderDataStream, &mut PenHandles) {
        let (spare, last_pen) = (&mut self.spare_stream, &mut self.last_pen);
        let stream = self.stream.get_or_insert_with(|| {
            *last_pen = PenHandles::NULL;
            spare.take().unwrap_or_default()
        });
        (stream, last_pen)
    }

    fn stream(&mut self) -> &mut RenderDataStream {
        self.recording().0
    }

    /// The handle of the brush, and its reference on the compositor taken.
    fn intern_brush(&mut self, brush: Option<&Rc<dyn IBrush>>) -> i32 {
        self.add_brush_resource(brush);
        let server_brush = brush_get_server(brush, self.compositor.as_deref());
        self.stream().resources.intern(server_brush)
    }

    /// The handles of the pen, and its reference on the compositor taken; the pen of the drawing before is not looked up again.
    fn intern_pen(&mut self, pen: Option<&Rc<dyn IPen>>) -> PenHandles {
        let Some(known) = pen else { return PenHandles::NULL };
        let (stream, last_pen) = self.recording();
        if stream.resources.is_client_pen(last_pen.client, known) {
            return *last_pen;
        }
        self.add_pen_resource(pen);
        let compositor = self.compositor.as_deref();
        let (server_pen, client_pen) = (pen_get_server(pen, compositor), pen_get_client(pen, compositor));
        let (stream, last_pen) = self.recording();
        *last_pen = stream.resources.intern_pen(server_pen, client_pen);
        *last_pen
    }

    fn add_brush_resource(&mut self, brush: Option<&Rc<dyn IBrush>>) {
        let (Some(compositor), Some(brush)) = (&self.compositor, brush) else { return };
        // Immutable brushes and composition brushes are referenced directly.
        if is_immutable_brush(&**brush) || brush.as_composition_brush().is_some() {
            return;
        }
        let Some(resource) = brush_render_resource(&**brush) else { return };
        if !self.resources_hash_set.insert(Rc::as_ptr(brush) as *const () as usize) {
            return;
        }
        resource.add_ref_on_compositor(compositor);
        self.resources.push(RecordedResource::Brush(brush.clone()));
    }

    fn add_pen_resource(&mut self, pen: Option<&Rc<dyn IPen>>) {
        let (Some(compositor), Some(pen)) = (&self.compositor, pen) else { return };
        if is_immutable_pen(&**pen) {
            return;
        }
        let Some(resource) = pen_render_resource(&**pen) else { return };
        if !self.resources_hash_set.insert(Rc::as_ptr(pen) as *const () as usize) {
            return;
        }
        resource.add_ref_on_compositor(compositor);
        self.resources.push(RecordedResource::Pen(pen.clone()));
    }

    /// Tracks an upper-layer mutable render resource (such as a `Ref<Geometry>`)
    /// so its server counterpart stays alive for as long as the resulting
    /// [`CompositionRenderData`] is alive.
    pub fn add_custom_resource(&mut self, resource: Rc<dyn ICompositionRenderResource>) {
        let Some(compositor) = &self.compositor else { return };
        if !self.resources_hash_set.insert(resource.resource_identity()) {
            return;
        }
        resource.add_ref_on_compositor(compositor);
        self.resources.push(RecordedResource::Custom(resource));
    }

    fn record_glyph_run(&mut self, foreground: Option<&Rc<dyn IBrush>>, glyph_run: Arc<dyn IGlyphRunImpl>) {
        self.add_brush_resource(foreground);
        let compositor = self.compositor.clone();
        let server_brush = brush_get_server(foreground, compositor.as_deref());
        self.stream().draw_glyph_run(server_brush, Some(glyph_run));
    }

    fn pushed_scope(&mut self, position_before: usize) {
        let stream = self.stream();
        let entry = PushEntry {
            emitted: true,
            position_before,
            position_after: stream.opcode_length(),
            depth_before: stream.depth() - 1,
        };
        self.push_stack.push(entry);
    }

    fn pushed_no_op_scope(&mut self) {
        self.push_stack.push(PushEntry::default());
    }

    /// Pops the most recently pushed scope (`push_clip`, `push_transform`,
    /// `push_opacity`, etc.). Empty scopes are elided automatically.
    pub fn pop_scope(&mut self) {
        let entry = self.push_stack.pop().expect("a pop without a matching push");
        if !entry.emitted {
            return;
        }
        let stream = self.stream();
        // Nothing was drawn inside the scope: drop the push instead of
        // closing it.
        if stream.opcode_length() == entry.position_after {
            stream.rewind(entry.position_before, entry.depth_before);
        } else {
            stream.pop();
        }
    }

    fn flush_stack(&mut self) {
        while !self.push_stack.is_empty() {
            self.pop_scope();
        }
    }

    /// Whether nothing was drawn since the context was made ready to record: what
    /// [`get_render_results`](Self::get_render_results) answers with `None`. The recording is
    /// left as it is; the renderer asks for a visual that has no composition visual, which
    /// gets one only when it draws (docs/porting/desktop-performance.md, section 9.41).
    pub fn recorded_nothing(&mut self) -> bool {
        self.flush_stack();
        self.resources.is_empty() && self.stream.as_ref().is_none_or(|stream| stream.opcode_length() == 0)
    }

    /// The bounds of what was drawn since the context was made ready to record; `None` if nothing
    /// was. The recording is left as it is.
    #[doc(hidden)]
    pub fn recorded_bounds(&mut self) -> Option<Rect> {
        self.flush_stack();
        self.stream.as_ref().and_then(|stream| stream.calculate_bounds())
    }

    /// Whether anything drawn since then is hit at `point`. The recording is left as it is.
    #[doc(hidden)]
    pub fn recorded_hit(&mut self, point: Point) -> bool {
        self.flush_stack();
        self.stream.as_ref().is_some_and(|stream| stream.hit_test(point))
    }

    /// Finishes the recording and returns the render data, registered for
    /// serialization on the compositor; `None` if nothing was drawn. The
    /// context is ready to record again.
    ///
    /// Panics if the context has no compositor.
    pub fn get_render_results(&mut self) -> Option<Rc<CompositionRenderData>> {
        let Some(compositor) = self.compositor.clone() else {
            panic!("the drawing context records without a compositor");
        };
        self.flush_stack();

        self.forget_resources();
        let stream = self.stream.take();
        match stream {
            Some(stream) if !self.resources.is_empty() || stream.opcode_length() > 0 => {
                let render_data = CompositionRenderData::new(&compositor, stream, &mut self.resources);
                self.resources.release_excess();
                compositor.register_for_serialization(render_data.clone());
                Some(render_data)
            }
            Some(mut stream) => {
                stream.recycle();
                self.spare_stream = Some(stream);
                None
            }
            None => None,
        }
    }

    /// Finishes the recording of a visual whose drawing is `previous`, and says what became of
    /// it. When what was recorded is what `previous` holds (the same operations on the same
    /// resources) the recording is discarded, its references released, and `previous` stays
    /// the drawing, so the render thread neither receives nor rebuilds it (an addition,
    /// desktop-performance.md section 9.14). A different drawing is given to `previous` itself
    /// when the visual is the only holder of it (`previous_is_shared` is unset): its
    /// server-side render data is sent the new recording instead of being disposed for a new
    /// one (FerroUI addition, desktop-performance.md, section 9.28). Otherwise the result is
    /// that of [`Self::get_render_results`]. The context is ready to record again.
    pub fn get_render_results_for(
        &mut self,
        previous: Option<&Rc<CompositionRenderData>>,
        previous_is_shared: bool,
    ) -> RecordedDrawing {
        self.flush_stack();
        if let (Some(previous), Some(stream)) = (previous, self.stream.as_ref()) {
            if previous.has_recording(stream, &self.resources) {
                self.reset();
                return RecordedDrawing::Same;
            }
            let drew = !self.resources.is_empty() || stream.opcode_length() > 0;
            if let (true, false, Some(compositor)) = (drew, previous_is_shared, self.compositor.clone()) {
                if let Some(stream) = self.stream.take() {
                    self.forget_resources();
                    let emptied = previous.replace_recording(stream, &mut self.resources);
                    self.resources.release_excess();
                    self.spare_stream.get_or_insert(emptied);
                    compositor.register_for_serialization(previous.clone());
                    return RecordedDrawing::Updated;
                }
            }
        }
        RecordedDrawing::New(self.get_render_results())
    }

    /// Finishes a compositor-less recording and returns what was recorded
    /// as the content of the scene brush `brush`; `None` if nothing was
    /// drawn. `rect` is the bounds of the content; without it the bounds of
    /// what was drawn are used.
    pub fn get_immediate_scene_brush_content(
        &mut self,
        brush: Rc<dyn ITileBrush>,
        rect: Option<Rect>,
        use_scalable_rasterization: bool,
    ) -> Option<Rc<ImmediateRenderDataSceneBrushContent>> {
        debug_assert!(self.compositor.is_none());
        self.flush_stack();

        match self.stream.take() {
            Some(stream) if stream.opcode_length() > 0 => Some(Rc::new(ImmediateRenderDataSceneBrushContent::new(
                brush,
                stream,
                rect,
                use_scalable_rasterization,
            ))),
            Some(mut stream) => {
                stream.dispose();
                None
            }
            None => None,
        }
    }

    /// Discards what has been recorded so far.
    pub fn reset(&mut self) {
        self.compositing_layers = None;
        if let Some(mut stream) = self.stream.take() {
            stream.dispose_resources();
            stream.recycle();
            self.spare_stream = Some(stream);
        }
        self.forget_resources();
        if let Some(compositor) = &self.compositor {
            for resource in self.resources.drain(..) {
                resource.with_resource(|r| r.release_on_compositor(compositor));
            }
        }
        self.resources.clear();
        self.push_stack.clear();
    }

    /// Empties the set of the resources of the recording, which are all in the list still.
    fn forget_resources(&mut self) {
        clear_items(&mut self.resources_hash_set, self.resources.iter().map(|resource| resource.identity().1));
        self.resources_hash_set.release_excess();
    }

    // --- Direct recording primitives (usable standalone or via `ferroui-base::media::DrawingContext`) ---

    /// Records a stroked line between `p1` and `p2`.
    pub fn draw_line(&mut self, pen: &Rc<dyn IPen>, p1: Point, p2: Point) {
        let pen = self.intern_pen(Some(pen));
        self.stream().record_line(pen, p1, p2);
    }

    /// Records an immutable platform geometry (`Arc<dyn IGeometryImpl>`).
    pub fn draw_geometry_impl(
        &mut self,
        brush: Option<&Rc<dyn IBrush>>,
        pen: Option<&Rc<dyn IPen>>,
        geometry: &Arc<dyn IGeometryImpl>,
    ) {
        if brush.is_none() && pen.is_none() {
            return;
        }
        let brush = self.intern_brush(brush);
        let pen = self.intern_pen(pen);
        self.stream().record_geometry(brush, pen, Some(RenderDataResource::GeometryImpl(geometry.clone())));
    }

    /// Records a mutable geometry tracked by an upper layer (e.g. `ferroui-base::media::Geometry`).
    pub fn draw_mutable_geometry(
        &mut self,
        brush: Option<&Rc<dyn IBrush>>,
        pen: Option<&Rc<dyn IPen>>,
        resource: Rc<dyn ICompositionRenderResource>,
        client: Rc<dyn IRenderDataGeometry>,
    ) {
        if brush.is_none() && pen.is_none() {
            return;
        }
        let brush = self.intern_brush(brush);
        let pen = self.intern_pen(pen);
        let geometry = match self.compositor.clone() {
            Some(compositor) => {
                self.add_custom_resource(resource.clone());
                let server = resource.get_for_compositor(&compositor);
                Some(RenderDataResource::ServerGeometry { server, client })
            }
            None => client.geometry_impl().map(RenderDataResource::GeometryImpl),
        };
        self.stream().record_geometry(brush, pen, geometry);
    }

    /// Records a filled and/or stroked rectangle with optional corner radii and box shadows.
    pub fn draw_rectangle(
        &mut self,
        brush: Option<&Rc<dyn IBrush>>,
        pen: Option<&Rc<dyn IPen>>,
        rrect: RoundedRect,
        box_shadows: &BoxShadows,
    ) {
        if rrect.is_empty() {
            return;
        }
        if brush.is_none() && pen.is_none() && *box_shadows == BoxShadows::default() {
            return;
        }
        let brush = self.intern_brush(brush);
        let pen = self.intern_pen(pen);
        self.stream().record_rectangle(brush, pen, rrect, box_shadows);
    }

    /// Records a filled and/or stroked ellipse inscribed in `rect`.
    pub fn draw_ellipse(&mut self, brush: Option<&Rc<dyn IBrush>>, pen: Option<&Rc<dyn IPen>>, rect: Rect) {
        if rect.is_empty() {
            return;
        }
        if brush.is_none() && pen.is_none() {
            return;
        }
        self.add_brush_resource(brush);
        self.add_pen_resource(pen);
        let compositor = self.compositor.clone();
        let server_brush = brush_get_server(brush, compositor.as_deref());
        let server_pen = pen_get_server(pen, compositor.as_deref());
        let client_pen = pen_get_client(pen, compositor.as_deref());
        self.stream().draw_ellipse(server_brush, server_pen, client_pen, rect);
    }

    /// Records a bitmap draw.
    pub fn draw_bitmap(
        &mut self,
        source: &RefCounted<SharedBitmapImpl>,
        opacity: f64,
        source_rect: Rect,
        dest_rect: Rect,
    ) {
        if source_rect.is_empty() || dest_rect.is_empty() {
            return;
        }
        // `source.Clone()`: the record has a counted reference of its own, so the bitmap outlives a caller
        // that disposes its reference before the compositor plays the record.
        self.stream().draw_bitmap(Some(source.clone_ref()), opacity, source_rect, dest_rect);
    }

    /// Records a custom draw operation.
    pub fn draw_custom(&mut self, custom: &Arc<dyn ICustomDrawOperation>) {
        self.stream().draw_custom(Some(custom.clone()));
    }

    /// Records a 3D scene snapshot.
    pub fn draw_scene_3d(&mut self, scene: &Arc<Scene3DSnapshot>, bounds: Rect) {
        // The snapshot is immutable and `Send`: it is recorded and sent as it is.
        self.stream().draw_scene_3d(Some(scene.clone()), bounds);
    }

    /// Records a shaped glyph run.
    pub fn draw_glyph_run(&mut self, foreground: Option<&Rc<dyn IBrush>>, glyph_run: &Rc<GlyphRun>) {
        if foreground.is_none() {
            return;
        }
        self.record_glyph_run(foreground, glyph_run.platform_impl());
    }

    /// Records a platform glyph run directly.
    pub fn draw_glyph_run_impl(&mut self, foreground: Option<&Rc<dyn IBrush>>, glyph_run: Arc<dyn IGlyphRunImpl>) {
        if foreground.is_none() {
            return;
        }
        self.record_glyph_run(foreground, glyph_run);
    }

    /// Records a glyph run translated to `origin`.
    pub fn draw_glyph_run_at(
        &mut self,
        foreground: &Rc<dyn IBrush>,
        origin: Point,
        glyph_run: &dyn Fn() -> Arc<dyn IGlyphRunImpl>,
    ) -> bool {
        self.push_transform(Matrix::create_translation(origin.x, origin.y));
        self.record_glyph_run(Some(foreground), glyph_run());
        self.pop_scope();
        true
    }

    /// Pushes a rectangular clip scope. Pair with [`pop_scope`](Self::pop_scope).
    pub fn push_clip(&mut self, rect: Rect) {
        let before = self.stream().opcode_length();
        self.stream().push_clip(RoundedRect::from_rect(rect));
        self.pushed_scope(before);
    }

    /// Pushes a rounded rectangular clip scope. Pair with [`pop_scope`](Self::pop_scope).
    pub fn push_rounded_clip(&mut self, rect: RoundedRect) {
        let before = self.stream().opcode_length();
        self.stream().push_clip(rect);
        self.pushed_scope(before);
    }

    /// Pushes an immutable platform geometry clip scope. Pair with [`pop_scope`](Self::pop_scope).
    pub fn push_geometry_impl_clip(&mut self, clip: &Arc<dyn IGeometryImpl>) {
        let before = self.stream().opcode_length();
        self.stream().push_geometry_clip(Some(RenderDataResource::GeometryImpl(clip.clone())));
        self.pushed_scope(before);
    }

    /// Pushes a mutable geometry clip scope tracked by an upper layer. Pair with [`pop_scope`](Self::pop_scope).
    pub fn push_mutable_geometry_clip(
        &mut self,
        resource: Rc<dyn ICompositionRenderResource>,
        client: Rc<dyn IRenderDataGeometry>,
    ) {
        let geometry = match self.compositor.clone() {
            Some(compositor) => {
                self.add_custom_resource(resource.clone());
                let server = resource.get_for_compositor(&compositor);
                Some(RenderDataResource::ServerGeometry { server, client })
            }
            None => client.geometry_impl().map(RenderDataResource::GeometryImpl),
        };
        let before = self.stream().opcode_length();
        self.stream().push_geometry_clip(geometry);
        self.pushed_scope(before);
    }

    /// Pushes an opacity scope. Pair with [`pop_scope`](Self::pop_scope).
    pub fn push_opacity(&mut self, opacity: f64) {
        if opacity == 1.0 {
            self.pushed_no_op_scope();
            return;
        }
        let before = self.stream().opcode_length();
        self.stream().push_opacity(opacity);
        self.pushed_scope(before);
    }

    /// Pushes an opacity mask scope. Pair with [`pop_scope`](Self::pop_scope).
    pub fn push_opacity_mask(&mut self, mask: &Rc<dyn IBrush>, bounds: Rect) {
        self.add_brush_resource(Some(mask));
        let before = self.stream().opcode_length();
        let compositor = self.compositor.clone();
        let server_brush = brush_get_server(Some(mask), compositor.as_deref());
        self.stream().push_opacity_mask(server_brush, bounds);
        self.pushed_scope(before);
    }

    /// Pushes a 2D matrix transform scope. Pair with [`pop_scope`](Self::pop_scope).
    pub fn push_transform(&mut self, matrix: Matrix) {
        if matrix.is_identity() {
            self.pushed_no_op_scope();
            return;
        }
        let before = self.stream().opcode_length();
        self.stream().push_transform(matrix);
        self.pushed_scope(before);
    }

    /// Pushes a render options scope. Pair with [`pop_scope`](Self::pop_scope).
    pub fn push_render_options(&mut self, render_options: RenderOptions) {
        let before = self.stream().opcode_length();
        self.stream().push_render_options(render_options);
        self.pushed_scope(before);
    }

    /// Pushes a text options scope. Pair with [`pop_scope`](Self::pop_scope).
    pub fn push_text_options(&mut self, text_options: TextOptions) {
        let before = self.stream().opcode_length();
        self.stream().push_text_options(text_options);
        self.pushed_scope(before);
    }

    /// Pushes an effect scope. Pair with [`pop_scope`](Self::pop_scope).
    pub fn push_effect(&mut self, effect: &Rc<dyn IEffect>, bounds: Rect) {
        let before = self.stream().opcode_length();
        let padding = EffectExtensions::get_effect_output_padding(Some(&**effect));
        let effect = EffectExtensions::to_immutable(effect);
        self.stream().push_effect(Some(effect), bounds.inflate_thickness(padding));
        self.pushed_scope(before);
    }

    /// Attempts to push a compositing layer scope. When it returns `true`, pair with [`pop_scope`](Self::pop_scope).
    pub fn try_push_compositing_layer(&mut self, blend: BitmapBlendingMode, opacity: f64, bounds: Rect) -> bool {
        let supported = *self.compositing_layers.get_or_insert_with(|| {
            FerroLocator::current()
                .get_service::<dyn crate::platform::IPlatformRenderInterface>()
                .is_some_and(|backend| backend.supports_compositing_layers())
        });
        if !supported {
            return false;
        }
        let before = self.stream().opcode_length();
        self.stream().push_compositing_layer(blend, opacity, bounds);
        self.pushed_scope(before);
        true
    }
}
