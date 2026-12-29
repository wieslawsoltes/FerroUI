//! UI-layer bridge between `ferroui-compositor` (Layer 2) and `ferroui-base` (Layer 3).
//!
//! Provides:
//! - Thread-local 8-byte opaque owner slab (`OPAQUE_OWNER_HOOKS`) binding
//!   [`CompositionDrawListVisual`] and [`CompositionDrawItem`] to UI-tree
//!   [`Visual`] weak references without expanding their allocator buckets.
//! - Thin UI wrappers for [`CompositionDrawListVisual`] and
//!   [`CompositionExperimentalAcrylicVisual`] preserving all `ferroui-base` APIs.
//! - Extension traits for [`CompositionDrawItem`], [`CompositionHitTarget`], and
//!   [`LoadedImageSurface`].
//! - [`IDrawingContextCore`] implementation for [`RenderDataDrawingContext`].
//! - [`GradientStopSource`] and [`IntoGradientStops`] for [`FerroList`].

use crate::collections::FerroList;
use crate::media::effects::IEffect;
use crate::media::imaging::BitmapBlendingMode;
use crate::media::ref_adapter::RefAdapter;
use crate::media::{
    BoxShadows, Geometry, GlyphRun, IBrush, IDrawingContextCore, IGradientStop, IPen, IntersectionResult,
    PlatformGeometry, RenderOptions, TextOptions,
};
use crate::platform::{
    IGeometryImpl, IGlyphRunImpl, IHitTestGeometry, ResourceDestination, SharedBitmapImpl, WebResourceError,
    WebResourceFuture, WebResourceLoader, WebResourceRequest,
};
use crate::rendering::scene3d::Scene3DSnapshot;
use crate::rendering::scene_graph::ICustomDrawOperation;
use crate::utilities::RefCounted;
use crate::{CornerRadius, Matrix, Point, Rect, Ref, RoundedRect, Visual, WeakRef};
use ferroui_compositor::brushes::{GradientStopList, GradientStopSource, IntoGradientStops};
use ferroui_compositor::drawing::{CompositionRenderData, RenderDataDrawingContext};
use ferroui_compositor::server::IServerVisualContent;
use ferroui_compositor::{
    CompositionDrawItem, CompositionHitTarget, CompositionVisual, Compositor, DrawItemList,
    ICompositionDrawListVisualExtension, ItemClip, LoadedImageSourceLoadStatus, LoadedImageSurface, OpaqueOwnerHooks,
    OpaqueOwnerSlot, ReplacedEntries,
};
use ferroui_system::threading::CancellationToken;
use std::any::Any;
use std::cell::RefCell;
use std::ops::Deref;
use std::rc::Rc;
use std::sync::Arc;

// ---------------------------------------------------------------------------
// 8-byte OpaqueOwnerSlot <-> WeakRef<Visual> thread-local slab
// ---------------------------------------------------------------------------

const FREE_END: u32 = u32::MAX;

enum SlabSlot {
    Occupied { weak: WeakRef<Visual>, refs: u32 },
    Free { next: u32 },
}

struct OpaqueOwnerSlab {
    slots: Vec<SlabSlot>,
    free_head: u32,
    live: usize,
}

impl OpaqueOwnerSlab {
    const fn new() -> Self {
        Self {
            slots: Vec::new(),
            free_head: FREE_END,
            live: 0,
        }
    }

    #[inline]
    fn raw_to_index(raw: u64) -> Option<usize> {
        if raw == 0 || (raw & 1) != 0 {
            return None;
        }
        Some(((raw >> 1) - 1) as usize)
    }

    #[inline]
    fn index_to_raw(index: usize) -> u64 {
        ((index as u64) + 1) << 1
    }

    fn insert(&mut self, weak: WeakRef<Visual>) -> u64 {
        let idx = if self.free_head != FREE_END {
            let idx = self.free_head as usize;
            if let SlabSlot::Free { next } = self.slots[idx] {
                self.free_head = next;
            }
            self.slots[idx] = SlabSlot::Occupied { weak, refs: 1 };
            idx
        } else {
            let idx = self.slots.len();
            self.slots.push(SlabSlot::Occupied { weak, refs: 1 });
            idx
        };
        self.live += 1;
        Self::index_to_raw(idx)
    }

    fn clone_raw(&mut self, raw: u64) -> u64 {
        let Some(idx) = Self::raw_to_index(raw) else {
            return 0;
        };
        let overflow_weak = match self.slots.get_mut(idx) {
            Some(SlabSlot::Occupied { refs, weak }) => {
                if let Some(next_refs) = refs.checked_add(1) {
                    *refs = next_refs;
                    return raw;
                }
                Some(weak.clone())
            }
            _ => return 0,
        };
        overflow_weak.map_or(0, |weak| self.insert(weak))
    }

    fn release_raw(&mut self, raw: u64) -> Option<WeakRef<Visual>> {
        let idx = Self::raw_to_index(raw)?;
        let slot = self.slots.get_mut(idx)?;
        match slot {
            SlabSlot::Occupied { refs, .. } if *refs > 1 => {
                *refs -= 1;
                None
            }
            SlabSlot::Occupied { .. } => {
                let old = std::mem::replace(slot, SlabSlot::Free { next: self.free_head });
                self.free_head = idx as u32;
                self.live = self.live.saturating_sub(1);
                if self.live == 0 && self.slots.len() > 256 {
                    self.slots.clear();
                    self.slots.shrink_to_fit();
                    self.free_head = FREE_END;
                }
                match old {
                    SlabSlot::Occupied { weak, .. } => Some(weak),
                    SlabSlot::Free { .. } => None,
                }
            }
            SlabSlot::Free { .. } => None,
        }
    }

    fn upgrade_raw(&self, raw: u64) -> Option<Ref<Visual>> {
        let idx = Self::raw_to_index(raw)?;
        match self.slots.get(idx)? {
            SlabSlot::Occupied { weak, .. } => weak.upgrade(),
            SlabSlot::Free { .. } => None,
        }
    }
}

crate::ferro_thread_local! {
    static OPAQUE_OWNER_SLAB: RefCell<OpaqueOwnerSlab> = const { RefCell::new(OpaqueOwnerSlab::new()) };
}

fn drop_opaque_owner(raw: u64) {
    // Take the WeakRef out before releasing the RefCell borrow so dropping it
    // can never cause a re-entrant borrow panic, and tolerate TLS teardown.
    let dropped = OPAQUE_OWNER_SLAB
        .try_with(|slab| slab.borrow_mut().release_raw(raw))
        .ok()
        .flatten();
    drop(dropped);
}

fn clone_opaque_owner(raw: u64) -> u64 {
    OPAQUE_OWNER_SLAB
        .try_with(|slab| slab.borrow_mut().clone_raw(raw))
        .unwrap_or(0)
}

#[inline]
pub(crate) fn visual_from_owner_raw(raw: u64) -> Option<Ref<Visual>> {
    OPAQUE_OWNER_SLAB
        .try_with(|slab| slab.borrow().upgrade_raw(raw))
        .ok()
        .flatten()
}

fn has_custom_hit_test_opaque(raw: u64) -> bool {
    visual_from_owner_raw(raw).is_some_and(|visual| visual.has_custom_hit_test())
}

fn custom_hit_test_opaque(raw: u64, point: Point) -> Option<bool> {
    visual_from_owner_raw(raw)?.custom_hit_test(point)
}

fn custom_hit_test_geometry_opaque(raw: u64, geometry: &dyn IHitTestGeometry) -> Option<IntersectionResult> {
    let visual = visual_from_owner_raw(raw)?;
    if let Some(geom) = geometry.as_any_geometry().and_then(|any| any.downcast_ref::<Ref<Geometry>>()) {
        return visual.custom_hit_test_geometry(geom);
    }
    let geom_impl = geometry.hit_test_geometry_impl()?;
    let geom = PlatformGeometry::new(geom_impl).upcast::<Geometry>();
    visual.custom_hit_test_geometry(&geom)
}

fn adorned_visual_opaque(raw: u64) -> Option<Rc<CompositionVisual>> {
    let adorner = visual_from_owner_raw(raw)?;
    let adorned = adorner.presentation_source()?.renderer().adorned_by(&adorner)?;
    adorned.composition_visual().map(|visual| (*visual).clone())
}

fn unfollow_adorner_opaque(raw: u64) {
    if let Some(adorner) = visual_from_owner_raw(raw) {
        adorner.follow(None);
    }
}

/// Hook table registered with `ferroui-compositor` by [`crate::ensure_platform_core_hooks`].
pub(crate) static OPAQUE_OWNER_HOOKS: OpaqueOwnerHooks = OpaqueOwnerHooks {
    drop_opaque: drop_opaque_owner,
    clone_opaque: clone_opaque_owner,
    has_custom_hit_test: has_custom_hit_test_opaque,
    custom_hit_test: custom_hit_test_opaque,
    custom_hit_test_geometry: custom_hit_test_geometry_opaque,
    adorned_visual: adorned_visual_opaque,
    unfollow_adorner: unfollow_adorner_opaque,
};

/// Allocates an 8-byte [`OpaqueOwnerSlot`] referencing `visual` weakly.
#[inline]
pub(crate) fn owner_slot_for_visual(visual: &Visual) -> OpaqueOwnerSlot {
    crate::ensure_platform_core_hooks();
    let raw = OPAQUE_OWNER_SLAB.with(|slab| slab.borrow_mut().insert(visual.to_ref().downgrade()));
    OpaqueOwnerSlot::from_opaque_raw(raw)
}

// ---------------------------------------------------------------------------
// UI-layer entry & extension traits for draw items and hit targets
// ---------------------------------------------------------------------------

/// Either a child visual that owns its own composition visual, or a child visual
/// rendered as a [`CompositionDrawItem`] in an ancestor's draw-list visual.
pub(crate) enum CompositionEntry {
    Visual(Ref<Visual>),
    Item(Ref<Visual>, Rc<CompositionDrawItem>),
}

/// UI-layer [`Visual`] bridge methods on [`CompositionDrawItem`].
pub(crate) trait CompositionDrawItemVisualExt {
    fn new_for_visual(
        element: &Visual,
        data: Option<Rc<CompositionRenderData>>,
        offset: (f64, f64),
        clip: Option<ItemClip>,
    ) -> Rc<CompositionDrawItem>;

    fn element(&self) -> Option<Ref<Visual>>;
}

impl CompositionDrawItemVisualExt for CompositionDrawItem {
    #[inline]
    fn new_for_visual(
        element: &Visual,
        data: Option<Rc<CompositionRenderData>>,
        offset: (f64, f64),
        clip: Option<ItemClip>,
    ) -> Rc<CompositionDrawItem> {
        CompositionDrawItem::new_with_owner(owner_slot_for_visual(element), data, offset, clip)
    }

    #[inline]
    fn element(&self) -> Option<Ref<Visual>> {
        self.opaque_owner_raw().and_then(visual_from_owner_raw)
    }
}

/// UI-layer [`Visual`] lookup on [`CompositionHitTarget`].
pub(crate) trait CompositionHitTargetVisualExt {
    fn element(&self) -> Option<Ref<Visual>>;
}

impl CompositionHitTargetVisualExt for CompositionHitTarget {
    #[inline]
    fn element(&self) -> Option<Ref<Visual>> {
        self.opaque_owner_raw().and_then(visual_from_owner_raw)
    }
}

// ---------------------------------------------------------------------------
// Thin UI wrappers for CompositionDrawListVisual & CompositionExperimentalAcrylicVisual
// ---------------------------------------------------------------------------

/// The composition visual of a visual of the visual tree: draws what the
/// visual rendered.
#[derive(Clone)]
#[repr(transparent)]
pub struct CompositionDrawListVisual(ferroui_compositor::CompositionDrawListVisual);

impl Deref for CompositionDrawListVisual {
    type Target = Rc<CompositionVisual>;

    #[inline]
    fn deref(&self) -> &Rc<CompositionVisual> {
        &self.0
    }
}

impl From<ferroui_compositor::CompositionDrawListVisual> for CompositionDrawListVisual {
    #[inline]
    fn from(inner: ferroui_compositor::CompositionDrawListVisual) -> Self {
        Self(inner)
    }
}

impl From<CompositionDrawListVisual> for ferroui_compositor::CompositionDrawListVisual {
    #[inline]
    fn from(wrapper: CompositionDrawListVisual) -> Self {
        wrapper.0
    }
}

impl CompositionDrawListVisual {
    /// Creates the composition visual of `visual`.
    pub fn new(compositor: &Rc<Compositor>, visual: &Visual) -> CompositionDrawListVisual {
        Self(ferroui_compositor::CompositionDrawListVisual::new_with_owner(
            compositor,
            owner_slot_for_visual(visual),
        ))
    }

    /// Creates a standalone draw list visual with no UI visual owner.
    pub fn new_standalone(compositor: &Rc<Compositor>) -> CompositionDrawListVisual {
        Self(ferroui_compositor::CompositionDrawListVisual::new_standalone(compositor))
    }

    /// The extension of the visual, if it has one.
    #[inline]
    pub fn extension(&self) -> Option<&Rc<dyn ICompositionDrawListVisualExtension>> {
        self.0.extension()
    }

    /// Creates the composition visual of `visual` for a class derived from
    /// the draw list visual: `server_content` creates the server-side
    /// counterpart (which wraps a `ServerCompositionDrawListVisual` and
    /// forwards to it), `extension` serializes what the derived class adds.
    pub fn with_extension(
        compositor: &Rc<Compositor>,
        visual: &Visual,
        server_content: impl FnOnce() -> Box<dyn IServerVisualContent> + Send + 'static,
        extension: Rc<dyn ICompositionDrawListVisualExtension>,
    ) -> CompositionDrawListVisual {
        Self(ferroui_compositor::CompositionDrawListVisual::with_extension_owner(
            compositor,
            owner_slot_for_visual(visual),
            server_content,
            extension,
        ))
    }

    /// The handle of `visual` as a draw list visual, if it is one.
    #[inline]
    pub fn from_visual(visual: &Rc<CompositionVisual>) -> Option<CompositionDrawListVisual> {
        ferroui_compositor::CompositionDrawListVisual::from_visual(visual).map(Self)
    }

    /// The underlying standalone `ferroui-compositor` draw list visual handle.
    #[inline]
    pub fn as_core(&self) -> &ferroui_compositor::CompositionDrawListVisual {
        &self.0
    }

    /// The visual of the visual tree this composition visual renders, if it is alive.
    #[inline]
    pub fn visual(&self) -> Option<Ref<Visual>> {
        self.0.opaque_owner_raw().and_then(visual_from_owner_raw)
    }

    #[inline]
    pub(crate) fn can_be_kept_out_of_tree(&self) -> bool {
        self.0.can_be_kept_out_of_tree()
    }

    #[inline]
    pub(crate) fn holds_drawing_items(&self) -> bool {
        self.0.holds_drawing_items()
    }

    #[inline]
    pub(crate) fn set_draw_items(&self, items: Vec<Rc<CompositionDrawItem>>, positions: Vec<u32>) {
        self.0.set_draw_items(items, positions);
    }

    #[inline]
    pub(crate) fn draw_items_or_empty(&self) -> &DrawItemList {
        self.0.draw_items_or_empty()
    }

    #[inline]
    pub(crate) fn replace_entries(&self, edits: Vec<ReplacedEntries>) {
        self.0.replace_entries(edits);
    }

    #[inline]
    pub(crate) fn follows(&self) -> bool {
        self.0.follows()
    }

    #[inline]
    pub(crate) fn set_follows(&self, value: bool) {
        self.0.set_follows(value);
    }

    #[inline]
    pub(crate) fn is_shown_over_another(&self) -> bool {
        self.0.is_shown_over_another()
    }

    #[inline]
    pub(crate) fn show_nowhere(&self) {
        self.0.show_nowhere();
    }

    #[inline]
    pub(crate) fn reorder_draw_items(&self, items: &[Rc<CompositionDrawItem>]) -> bool {
        self.0.reorder_draw_items(items)
    }

    #[inline]
    pub(crate) fn clear_draw_items(&self) {
        self.0.clear_draw_items();
    }

    #[inline]
    pub(crate) fn set_departed(&self, departed: bool) {
        self.0.set_departed(departed);
    }

    #[inline]
    pub(crate) fn set_shown_through(&self) {
        self.0.set_shown_through();
    }

    #[inline]
    pub fn draw_list(&self) -> Option<Rc<CompositionRenderData>> {
        self.0.draw_list()
    }

    #[inline]
    pub fn invalidate_draw_list_content(&self) {
        self.0.invalidate_draw_list_content();
    }

    #[inline]
    pub fn set_draw_list(&self, value: Option<Rc<CompositionRenderData>>) {
        self.0.set_draw_list(value);
    }
}

/// A draw list visual that draws an acrylic rectangle below its content.
#[derive(Clone)]
pub struct CompositionExperimentalAcrylicVisual(CompositionDrawListVisual);

impl Deref for CompositionExperimentalAcrylicVisual {
    type Target = CompositionDrawListVisual;

    #[inline]
    fn deref(&self) -> &CompositionDrawListVisual {
        &self.0
    }
}

impl CompositionExperimentalAcrylicVisual {
    pub fn new(compositor: &Rc<Compositor>, visual: &Visual) -> CompositionExperimentalAcrylicVisual {
        let inner = ferroui_compositor::CompositionDrawListVisual::new_acrylic_with_owner(
            compositor,
            owner_slot_for_visual(visual),
        );
        CompositionExperimentalAcrylicVisual(CompositionDrawListVisual(inner))
    }

    /// The handle of `visual` as an acrylic visual, if it is one.
    pub fn from_visual(visual: &Rc<CompositionVisual>) -> Option<CompositionExperimentalAcrylicVisual> {
        let core = ferroui_compositor::CompositionExperimentalAcrylicVisual::from_visual(visual)?;
        Some(CompositionExperimentalAcrylicVisual(CompositionDrawListVisual(
            core.as_draw_list_visual().clone(),
        )))
    }

    /// The draw list visual this visual is.
    #[inline]
    pub fn as_draw_list_visual(&self) -> &CompositionDrawListVisual {
        &self.0
    }

    #[inline]
    fn as_core(&self) -> ferroui_compositor::CompositionExperimentalAcrylicVisual {
        ferroui_compositor::CompositionExperimentalAcrylicVisual::from_visual(&self.0)
            .expect("an acrylic visual handle wraps an acrylic visual")
    }

    pub fn material(&self) -> crate::media::ImmutableExperimentalAcrylicMaterial {
        self.as_core().material()
    }

    pub fn set_material(&self, value: crate::media::ImmutableExperimentalAcrylicMaterial) {
        self.as_core().set_material(value);
    }

    pub fn corner_radius(&self) -> CornerRadius {
        self.as_core().corner_radius()
    }

    pub fn set_corner_radius(&self, value: CornerRadius) {
        self.as_core().set_corner_radius(value);
    }
}

// ---------------------------------------------------------------------------
// LoadedImageSurface async URI loader extension
// ---------------------------------------------------------------------------

/// Asynchronous URI loading extension for [`LoadedImageSurface`] using [`WebResourceLoader`].
pub trait LoadedImageSurfaceUriExt {
    /// Asynchronously fetches `request` through the universal [`WebResourceLoader`] and builds a
    /// [`LoadedImageSurface`] from the decoded bitmap, releasing the raw payload lease immediately
    /// after decoding.
    fn start_load_from_uri_async(
        compositor: &Rc<Compositor>,
        request: WebResourceRequest,
        cancellation_token: &CancellationToken,
    ) -> WebResourceFuture<Rc<LoadedImageSurface>>;
}

impl LoadedImageSurfaceUriExt for LoadedImageSurface {
    fn start_load_from_uri_async(
        compositor: &Rc<Compositor>,
        mut request: WebResourceRequest,
        cancellation_token: &CancellationToken,
    ) -> WebResourceFuture<Rc<LoadedImageSurface>> {
        let compositor = Rc::clone(compositor);
        request.destination = ResourceDestination::Image;
        let fut = WebResourceLoader::load(request, cancellation_token);
        Box::pin(async move {
            match fut.await {
                Ok(lease) => {
                    let mut stream = lease.to_stream();
                    let surface = LoadedImageSurface::start_load_from_stream(&compositor, &mut *stream);
                    drop(stream);
                    drop(lease);
                    surface
                }
                Err(err) => {
                    let status = match err {
                        WebResourceError::NotFound(_)
                        | WebResourceError::Forbidden(_)
                        | WebResourceError::Timeout
                        | WebResourceError::Network(_) => LoadedImageSourceLoadStatus::NetworkError,
                        WebResourceError::InvalidUri(_) | WebResourceError::SizeLimitExceeded { .. } => {
                            LoadedImageSourceLoadStatus::InvalidFormat
                        }
                        WebResourceError::UnsupportedScheme(_)
                        | WebResourceError::Canceled
                        | WebResourceError::Io(_) => LoadedImageSourceLoadStatus::Other,
                    };
                    LoadedImageSurface::empty_with_status(&compositor, status)
                }
            }
        })
    }
}

// ---------------------------------------------------------------------------
// IDrawingContextCore for RenderDataDrawingContext
// ---------------------------------------------------------------------------

impl IDrawingContextCore for RenderDataDrawingContext {
    fn draw_line_core(&mut self, pen: &Rc<dyn IPen>, p1: Point, p2: Point) {
        self.draw_line(pen, p1, p2);
    }

    fn draw_geometry_impl_core(
        &mut self,
        brush: Option<&Rc<dyn IBrush>>,
        pen: Option<&Rc<dyn IPen>>,
        geometry: &Arc<dyn IGeometryImpl>,
    ) {
        self.draw_geometry_impl(brush, pen, geometry);
    }

    fn draw_geometry_core(
        &mut self,
        brush: Option<&Rc<dyn IBrush>>,
        pen: Option<&Rc<dyn IPen>>,
        geometry: &Ref<Geometry>,
    ) {
        let adapter = Rc::new(RefAdapter(geometry.clone()));
        self.draw_mutable_geometry(brush, pen, adapter.clone(), adapter);
    }

    fn draw_rectangle_core(
        &mut self,
        brush: Option<&Rc<dyn IBrush>>,
        pen: Option<&Rc<dyn IPen>>,
        rrect: RoundedRect,
        box_shadows: &BoxShadows,
    ) {
        self.draw_rectangle(brush, pen, rrect, box_shadows);
    }

    fn draw_ellipse_core(&mut self, brush: Option<&Rc<dyn IBrush>>, pen: Option<&Rc<dyn IPen>>, rect: Rect) {
        self.draw_ellipse(brush, pen, rect);
    }

    fn draw_bitmap(
        &mut self,
        source: &RefCounted<SharedBitmapImpl>,
        opacity: f64,
        source_rect: Rect,
        dest_rect: Rect,
    ) {
        RenderDataDrawingContext::draw_bitmap(self, source, opacity, source_rect, dest_rect);
    }

    fn custom(&mut self, custom: &Arc<dyn ICustomDrawOperation>) {
        self.draw_custom(custom);
    }

    fn draw_scene_3d_core(&mut self, scene: &Arc<Scene3DSnapshot>, bounds: Rect) {
        self.draw_scene_3d(scene, bounds);
    }

    fn draw_glyph_run(&mut self, foreground: Option<&Rc<dyn IBrush>>, glyph_run: &Rc<GlyphRun>) {
        RenderDataDrawingContext::draw_glyph_run(self, foreground, glyph_run);
    }

    fn draw_glyph_run_at(
        &mut self,
        foreground: &Rc<dyn IBrush>,
        origin: Point,
        glyph_run: &dyn Fn() -> Arc<dyn IGlyphRunImpl>,
    ) -> bool {
        RenderDataDrawingContext::draw_glyph_run_at(self, foreground, origin, glyph_run)
    }

    fn push_clip_core(&mut self, rect: Rect) {
        self.push_clip(rect);
    }

    fn push_rounded_clip_core(&mut self, rect: RoundedRect) {
        self.push_rounded_clip(rect);
    }

    fn push_geometry_clip_core(&mut self, clip: &Ref<Geometry>) {
        let adapter = Rc::new(RefAdapter(clip.clone()));
        self.push_mutable_geometry_clip(adapter.clone(), adapter);
    }

    fn push_opacity_core(&mut self, opacity: f64) {
        self.push_opacity(opacity);
    }

    fn push_opacity_mask_core(&mut self, mask: &Rc<dyn IBrush>, bounds: Rect) {
        self.push_opacity_mask(mask, bounds);
    }

    fn push_transform_core(&mut self, matrix: Matrix) {
        self.push_transform(matrix);
    }

    fn push_render_options_core(&mut self, render_options: RenderOptions) {
        self.push_render_options(render_options);
    }

    fn push_text_options_core(&mut self, text_options: TextOptions) {
        self.push_text_options(text_options);
    }

    fn push_effect_core(&mut self, effect: &Rc<dyn IEffect>, bounds: Rect) {
        self.push_effect(effect, bounds);
    }

    fn try_push_compositing_layer_core(&mut self, blend: BitmapBlendingMode, opacity: f64, bounds: Rect) -> bool {
        self.try_push_compositing_layer(blend, opacity, bounds)
    }

    fn pop_compositing_layer_core(&mut self) {
        self.pop_scope();
    }

    fn pop_clip_core(&mut self) {
        self.pop_scope();
    }

    fn pop_geometry_clip_core(&mut self) {
        self.pop_scope();
    }

    fn pop_opacity_core(&mut self) {
        self.pop_scope();
    }

    fn pop_opacity_mask_core(&mut self) {
        self.pop_scope();
    }

    fn pop_transform_core(&mut self) {
        self.pop_scope();
    }

    fn pop_render_options_core(&mut self) {
        self.pop_scope();
    }

    fn pop_text_options_core(&mut self) {
        self.pop_scope();
    }

    fn pop_effect_core(&mut self) {
        self.pop_scope();
    }

    fn dispose_core(&mut self) {
        self.reset();
    }
}

// ---------------------------------------------------------------------------
// FerroList<Rc<dyn IGradientStop>> <-> GradientStopSource / IntoGradientStops
// ---------------------------------------------------------------------------

impl GradientStopSource for FerroList<Rc<dyn IGradientStop>> {
    fn gradient_stops(&self) -> Vec<Rc<dyn IGradientStop>> {
        self.to_vec()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IntoGradientStops for FerroList<Rc<dyn IGradientStop>> {
    fn into_gradient_stops(self) -> (GradientStopList, Option<Rc<dyn GradientStopSource>>) {
        let list = GradientStopList::from_items(self.to_vec());
        (list, Some(Rc::new(self)))
    }
}
