//! Server-side `CompositionVisual` counterpart.
//!
//! Upstream this is a class hierarchy rooted at `ServerCompositionVisual`.
//! Here every server visual is one [`ServerCompositionVisual`]: the state
//! and behaviour of the base class (and of the container class, which every
//! concrete class derives from), plus a [`IServerVisualContent`] that holds
//! what a concrete class adds and overrides. The parts of the upstream
//! partial class live in the submodules of this module.

mod act;
mod adorners;
mod composition_clip;
mod computed_properties;
mod dirty_inputs;
mod moves;
mod opacity_mask;
mod places_below;
#[cfg(test)]
mod questions_tests;
mod readback;
#[cfg(test)]
mod readback_tests;
mod render;
mod server_composition_visual_cache;
mod update;
mod walker;
mod winui_members;

#[doc(hidden)]
pub use adorners::AdornedPlace;
#[cfg(any(test, feature = "testing"))]
pub use moves::move_all_visuals;
#[cfg(any(test, feature = "testing"))]
pub use update::take_update_walks;
pub(crate) use moves::Moves;
pub(crate) use places_below::open_below_group;
pub use readback::{ReadbackData, VisualReadback};
pub use server_composition_visual_cache::{KeptSurfacePool, ServerCompositionVisualCache};
#[cfg(any(test, feature = "testing"))]
pub use server_composition_visual_cache::{
    keep_all_visuals, with_application_drawings, KEPT_IDLE_EVICT_FRAMES, KEPT_MOVES_FOR, KEPT_SETTLED_FRAMES,
};
pub use walker::TreeWalkerFrame;

use super::{
    CompositionProperty, IAnimatedServerObject, IServerAnimatedPropertyHost, IServerObject, IServerPropertyHost,
    IServerRenderResource, IServerRenderResourceObserver, ServerCompositionBitmapCache, ServerCompositionTarget,
    ServerCompositionVisualCollection, ServerCompositor, ServerDrawItems, ServerObject, ServerValueChange,
    ServerVisualRenderContext,
};
use crate::media::{EffectExtensions, IBrush, IImmutableEffect, RenderOptions, TextOptions};
use crate::numerics::Quaternion;
use crate::platform::{IDrawingContextImpl, IGeometryImpl, LtrbRect};
use crate::animations::IAnimationInstance;
use crate::expressions::{ExpressionVariant, IExpressionObject};
use crate::generated::{
    ServerCompositionContainerVisualHooks, ServerCompositionContainerVisualProps, ServerCompositionVisualHooks,
    ServerCompositionVisualProps,
};
use crate::transport::BatchStreamReader;
use crate::utilities::OptionCell;
use crate::{Matrix, Rect, Thickness, Vector, Vector3D};
use std::any::{Any, TypeId};
use std::cell::Cell;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::Duration;

/// What the content of a visual draws itself.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OwnDrawing {
    Nothing,
    /// All of it with `render_core`, and within these bounds.
    Within(LtrbRect),
    /// Before its children, after them, or anywhere.
    Unknown,
}

/// What a concrete server visual class adds to [`ServerCompositionVisual`]:
/// its own properties and its overrides of the virtual members.
pub trait IServerVisualContent: 'static {
    /// What the content draws itself, for a frame that is drawn in many small rectangles with one
    /// walk of the scene (desktop-performance.md, section 9.150).
    #[doc(hidden)]
    fn own_drawing(&self) -> OwnDrawing {
        OwnDrawing::Unknown
    }

    /// `DeserializeChangesCore` of the class; the default is the one of the
    /// container visual.
    fn deserialize_changes_core(
        &self,
        visual: &ServerCompositionVisual,
        reader: &mut BatchStreamReader<'_>,
        committed_at: Duration,
    ) {
        visual.base_deserialize_changes_core(reader, committed_at);
    }

    fn compute_own_content_bounds(&self, _visual: &ServerCompositionVisual) -> Option<LtrbRect> {
        None
    }

    fn render_core(
        &self,
        _visual: &ServerCompositionVisual,
        _context: &mut ServerVisualRenderContext<'_>,
        _current_transformed_clip: LtrbRect,
    ) {
    }

    fn size_changed(&self, _visual: &ServerCompositionVisual) {}

    /// Whether what the content draws may be another drawing when the size of the visual is
    /// another one (not from upstream; docs/porting/desktop-performance.md, section 9.131).
    /// A content that says no is not drawn again for a new size alone.
    fn draws_by_size(&self) -> bool {
        true
    }

    fn on_attached_to_root(&self, _visual: &ServerCompositionVisual, _target: &Rc<ServerCompositionTarget>) {}

    fn on_detached_from_root(&self, _visual: &ServerCompositionVisual, _target: &Rc<ServerCompositionTarget>) {}

    fn push_clip_to_bounds(&self, visual: &ServerCompositionVisual, canvas: &mut dyn IDrawingContextImpl) {
        let size = visual.size();
        canvas.push_clip(Rect::new(0.0, 0.0, size.x, size.y));
    }

    fn has_effect(&self, visual: &ServerCompositionVisual) -> bool {
        visual.has_effect()
    }

    /// A render resource the content depends on changed.
    fn dependency_queued_invalidate(&self, _visual: &ServerCompositionVisual) {}

    /// Called by the render walk after the children of the visual were
    /// rendered, before the opacity mask, effect, clips and transform of the
    /// visual are popped: what `render_core` pushed for the children is
    /// popped here (not from upstream; the layer of a layer visual).
    fn render_after_children(&self, _visual: &ServerCompositionVisual, _context: &mut ServerVisualRenderContext<'_>) {}

    /// What the content adds around the bounds of the subtree, like the
    /// output padding of an effect (not from upstream; the shadow of a layer
    /// visual). `None` for nothing.
    fn sub_tree_bounds_padding(&self, _visual: &ServerCompositionVisual) -> Option<crate::Thickness> {
        None
    }

    /// Whether the bounds of the own content depend on other visuals and are
    /// computed again when the update pass of the target reaches the visual
    /// (not from upstream; a redirect visual covers the bounds of its source
    /// as that pass leaves them).
    fn has_update_pass_content_bounds(&self) -> bool {
        false
    }

    /// The generated property block of the given type, if the class has
    /// one of its own.
    fn find_props(&self, _type_id: TypeId) -> Option<&dyn Any> {
        None
    }

    fn get_composition_property(&self, name: &str) -> Option<&'static CompositionProperty> {
        ServerCompositionContainerVisualProps::get_composition_property(name)
    }

    /// The drawing items the content shows between the child visuals (not from upstream;
    /// docs/porting/desktop-performance.md, section 9.42). `None` for a content without any.
    fn draw_items(&self) -> Option<&ServerDrawItems> {
        None
    }

    /// Releases cached GPU fragments kept by this visual content.
    fn release_gpu_resources(&self) {}

    /// The visual has been disposed on the UI thread.
    fn dispose(&self, _visual: &ServerCompositionVisual) {}

    fn as_any(&self) -> &dyn Any;
}

const DELAY_PROPAGATE_NEEDS_BOUNDS_UPDATE: u8 = 1 << 0;
const DELAY_PROPAGATE_IS_DIRTY_FOR_RENDER: u8 = 1 << 1;
const DELAY_PROPAGATE_HAS_EXTRA_DIRTY_RECTS: u8 = 1 << 2;

/// Server-side `CompositionVisual` counterpart. Is responsible for
/// computing the transformation matrix, for applying various visual
/// properties before calling visual-specific drawing code and for notifying
/// the [`ServerCompositionTarget`] for new dirty rects.
pub struct ServerCompositionVisual {
    this: Weak<ServerCompositionVisual>,
    // The compositor is the one of `object`: a visual has no reference of
    // its own to it, which would be eight bytes of every visual of a tree.
    object: ServerObject,
    props: ServerCompositionContainerVisualProps,
    content: Box<dyn IServerVisualContent>,
    children: Option<Rc<ServerCompositionVisualCollection>>,
    cache: OptionCell<Rc<ServerCompositionVisualCache>>,
    disposed: Cell<bool>,

    // Act
    att_helper: act::AttHelper,

    // Dirty flags, handled by RecomputeOwnProperties
    combined_transform_dirty: Cell<bool>,
    /// The transform is computed again for a new size alone: the visual is drawn again only
    /// when it is another one (section 9.131).
    transform_dirty_by_size: Cell<bool>,
    clip_size_dirty: Cell<bool>,
    own_bounds_dirty: Cell<bool>,
    composition_fields_dirty: Cell<bool>,
    content_changed: Cell<bool>,
    /// Packed `DELAY_PROPAGATE_*` flags (needs bounds update, dirty for render, extra dirty rects).
    delay_propagate_flags: Cell<u8>,

    // Dirty rect, re-render flags, set by PropagateFlags
    needs_bounding_box_update: Cell<bool>,
    is_dirty_for_render: Cell<bool>,
    is_dirty_for_render_in_subgraph: Cell<bool>,

    // Transform that accounts for offset, RenderTransform and other
    // properties of _this_ visual that is used to transform to parent's
    // coordinate space. Updated by RecomputeOwnProperties pass
    pub(crate) own_transform: Cell<Option<Matrix>>,
    // The bounds of this visual's own content, excluding children.
    // Coordinate space: local. Updated by RecomputeOwnProperties pass
    pub(crate) own_content_bounds: Cell<Option<LtrbRect>>,
    // The bounds of this visual and its subtree. Coordinate space: local.
    // Updated by: PreSubgraph, PostSubraph (recursive)
    sub_tree_bounds: Cell<Option<LtrbRect>>,
    // The bounds of this visual and its subtree. Coordinate space: parent.
    // Updated by: PostSubgraph
    pub(crate) transformed_sub_tree_bounds: Cell<Option<LtrbRect>>,
    // Visual's own clip area. Coordinate space: local
    pub(crate) own_clip_rect: Cell<Option<LtrbRect>>,
    needs_to_add_extra_dirty_rect_to_dirty_region: Cell<bool>,
    extra_dirty_rect: Cell<LtrbRect>,
    combined_transform_matrix: Cell<Matrix>,

    // Dirty inputs
    enqueued_for_own_properties_recompute: Cell<bool>,
    /// What the drawing items of the content are to the passes (`HAS_DRAW_ITEMS`,
    /// `DRAW_ITEMS_DIRTY`): one byte, so that a visual is not larger for them.
    draw_item_flags: Cell<u8>,
    /// 8-bit horizontal Y-strip band visibility bitmask computed during banded rendering (#1364):
    /// packs into existing padding next to `draw_item_flags` with zero struct size growth.
    band_mask: Cell<u8>,
    /// Where the visual is among the children of its parent, for the table the parent's
    /// collection keeps of many children (section 9.48); what it says is checked where it is used.
    index_in_parent: Cell<u32>,

    // Readback
    readback: Arc<VisualReadback>,
    /// The readback pass of the compositor the visual is in the queue of
    /// (zero: none yet). A stamp in place of a flag, so that the pass does
    /// not have to touch the visual to clear it.
    readback_enqueued_pass: Cell<u64>,
    /// Where in the queue of that pass the visual is (32 bits, as the place among the children
    /// is: the two share a word, and the visual stays in its block of 640 bytes).
    readback_queue_index: Cell<u32>,
    /// Whether the entry of that pass holds a copy of the values; left as it
    /// is when the pass ends.
    readback_snapshot: Cell<bool>,
}

impl ServerCompositionVisual {
    /// Creates a server visual. `children` is the server side of the
    /// children collection (created before the visual by the UI thread),
    /// `readback` the readback slots shared with the UI-thread visual, and
    /// `content` the concrete class.
    pub fn new(
        compositor: &Rc<ServerCompositor>,
        children: Option<Rc<ServerCompositionVisualCollection>>,
        readback: Arc<VisualReadback>,
        content: Box<dyn IServerVisualContent>,
    ) -> Rc<ServerCompositionVisual> {
        if content.as_any().is::<super::ServerSpriteVisual>()
            || content.as_any().is::<super::ServerCompositionSolidColorVisual>()
        {
            compositor.note_opaque_occluder_visual();
        }
        Rc::new_cyclic(|this: &Weak<ServerCompositionVisual>| {
            let owner: Weak<dyn IAnimatedServerObject> = this.clone();
            ServerCompositionVisual {
                this: this.clone(),
                object: ServerObject::new(compositor, owner),
                props: ServerCompositionContainerVisualProps::new(),
                content,
                children,
                cache: OptionCell::new(),
                disposed: Cell::new(false),
                att_helper: act::AttHelper::default(),
                combined_transform_dirty: Cell::new(false),
                transform_dirty_by_size: Cell::new(false),
                clip_size_dirty: Cell::new(false),
                own_bounds_dirty: Cell::new(false),
                composition_fields_dirty: Cell::new(false),
                content_changed: Cell::new(false),
                delay_propagate_flags: Cell::new(0),
                needs_bounding_box_update: Cell::new(false),
                is_dirty_for_render: Cell::new(false),
                is_dirty_for_render_in_subgraph: Cell::new(false),
                own_transform: Cell::new(None),
                own_content_bounds: Cell::new(None),
                sub_tree_bounds: Cell::new(None),
                transformed_sub_tree_bounds: Cell::new(None),
                own_clip_rect: Cell::new(None),
                needs_to_add_extra_dirty_rect_to_dirty_region: Cell::new(false),
                extra_dirty_rect: Cell::new(LtrbRect::default()),
                combined_transform_matrix: Cell::new(Matrix::IDENTITY),
                enqueued_for_own_properties_recompute: Cell::new(false),
                draw_item_flags: Cell::new(0),
                band_mask: Cell::new(0xFF),
                index_in_parent: Cell::new(0),
                readback,
                readback_enqueued_pass: Cell::new(0),
                readback_queue_index: Cell::new(0),
                readback_snapshot: Cell::new(false),
            }
        })
    }

    /// Last computed 8-bit Y-strip band visibility bitmask (`#1364`).
    #[inline]
    pub fn band_mask(&self) -> u8 {
        self.band_mask.get()
    }

    /// Updates the 8-bit Y-strip band visibility bitmask (`#1364`).
    #[inline]
    pub(crate) fn set_band_mask(&self, mask: u8) {
        self.band_mask.set(mask);
    }

    /// A weak handle of the visual.
    pub fn weak(&self) -> Weak<ServerCompositionVisual> {
        self.this.clone()
    }

    fn rc(&self) -> Option<Rc<ServerCompositionVisual>> {
        self.this.upgrade()
    }

    /// The compositor of the visual, while it is alive.
    pub fn compositor(&self) -> Option<Rc<ServerCompositor>> {
        self.object.compositor()
    }

    /// The `ServerObject` part: activation and animations.
    pub fn object(&self) -> &ServerObject {
        &self.object
    }

    pub fn activate(&self) {
        self.object.activate();
    }

    pub fn deactivate(&self) {
        self.object.deactivate();
    }

    /// The concrete class of the visual.
    pub fn content(&self) -> &dyn IServerVisualContent {
        &*self.content
    }

    /// The concrete class of the visual as `T`.
    pub fn content_as<T: IServerVisualContent>(&self) -> Option<&T> {
        self.content.as_any().downcast_ref::<T>()
    }

    pub fn children(&self) -> Option<&Rc<ServerCompositionVisualCollection>> {
        self.children.as_ref()
    }

    /// Where the visual says it is among the children of its parent (section 9.48).
    #[inline]
    pub(crate) fn index_in_parent(&self) -> usize {
        self.index_in_parent.get() as usize
    }

    pub(crate) fn set_index_in_parent(&self, index: usize) {
        self.index_in_parent.set(index as u32);
    }

    /// Whether the update pass has something to do in the visual or below it: what the table of
    /// the parent's children holds of the visual when it is made.
    pub(crate) fn update_pass_comes_here(&self) -> bool {
        self.is_dirty_for_render.get()
            || self.is_dirty_for_render_in_subgraph.get()
            || self.needs_bounding_box_update.get()
            || self.needs_to_add_extra_dirty_rect_to_dirty_region.get()
            || self.content_changed.get()
            || self.draw_items_dirty()
    }

    /// The update pass has something to do in `child` of the visual or below it.
    #[inline]
    fn child_is_dirty(&self, child: &ServerCompositionVisual) {
        if let Some(children) = &self.children {
            children.child_is_dirty(child);
        }
    }

    pub fn cache(&self) -> Option<Rc<ServerCompositionVisualCache>> {
        self.cache.handle()
    }

    /// The generated properties of the visual class.
    pub fn visual_props(&self) -> &ServerCompositionVisualProps {
        self.props.base()
    }

    // --- generated properties, typed ---------------------------------------

    pub fn root(&self) -> Option<Rc<ServerCompositionTarget>> {
        self.props.base().root().and_then(|o| o.into_any_rc().downcast::<ServerCompositionTarget>().ok())
    }

    pub fn parent(&self) -> Option<Rc<ServerCompositionVisual>> {
        self.props.base().parent().and_then(|o| o.into_any_rc().downcast::<ServerCompositionVisual>().ok())
    }

    pub fn adorned_visual(&self) -> Option<Rc<ServerCompositionVisual>> {
        self.props.base().adorned_visual().and_then(|o| o.into_any_rc().downcast::<ServerCompositionVisual>().ok())
    }

    pub fn cache_mode(&self) -> Option<Rc<ServerCompositionBitmapCache>> {
        self.props.base().cache_mode().and_then(|o| o.into_any_rc().downcast::<ServerCompositionBitmapCache>().ok())
    }

    // --- the same, where nothing is cloned -----------------------------------
    //
    // The passes of a frame ask these of every visual they come to. Nearly all have none of the
    // rarely set properties, which is one test for all that are asked one after another.

    #[inline]
    #[doc(hidden)]
    pub fn has_root(&self) -> bool {
        self.props.base().has_root()
    }

    #[inline]
    pub(crate) fn has_parent(&self) -> bool {
        self.props.base().has_parent()
    }

    #[inline]
    pub(crate) fn has_adorned_visual(&self) -> bool {
        self.props.base().has_adorned_visual()
    }

    #[inline]
    pub(crate) fn has_parent_for_transform(&self) -> bool {
        self.props.base().has_parent_for_transform()
    }

    #[inline]
    pub(crate) fn has_clip(&self) -> bool {
        self.props.base().has_clip()
    }

    #[inline]
    pub(crate) fn has_composition_clip(&self) -> bool {
        self.props.base().has_composition_clip()
    }

    #[inline]
    pub(crate) fn has_opacity_mask(&self) -> bool {
        self.props.base().has_opacity_mask_brush()
    }

    #[inline]
    pub(crate) fn has_effect(&self) -> bool {
        self.props.base().has_effect()
    }

    #[inline]
    pub(crate) fn has_backdrop_effect(&self) -> bool {
        self.props.base().has_backdrop_effect()
    }

    #[inline]
    pub(crate) fn has_cache(&self) -> bool {
        self.cache.is_some()
    }

    /// What `read` makes of the target of the visual. It must not ask the visual for its target.
    #[inline]
    pub(crate) fn with_root<R>(&self, read: impl FnOnce(&ServerCompositionTarget) -> R) -> Option<R> {
        self.props.base().with_root(|root| root?.as_any().downcast_ref::<ServerCompositionTarget>().map(read))
    }

    /// What `read` makes of the parent of the visual. It must not ask the visual for its parent.
    #[inline]
    pub(crate) fn with_parent<R>(&self, read: impl FnOnce(&ServerCompositionVisual) -> R) -> Option<R> {
        self.props.base().with_parent(|parent| parent?.as_any().downcast_ref::<ServerCompositionVisual>().map(read))
    }

    /// How far the effect of the visual reaches beyond what it is applied to; `None` without one.
    pub(super) fn effect_padding(&self) -> Option<Thickness> {
        self.props
            .base()
            .with_effect(|effect| effect.map(|effect| EffectExtensions::get_effect_output_padding(Some(&**effect))))
    }

    /// Whether something in the target of the visual paints what is behind it.
    pub(super) fn is_among_backdrops(&self) -> bool {
        self.with_root(|root| root.has_backdrops()).unwrap_or(false)
    }

    pub fn visible(&self) -> bool {
        self.props.base().visible()
    }

    pub fn opacity(&self) -> f32 {
        self.props.base().opacity()
    }

    pub fn clip(&self) -> Option<Arc<dyn IGeometryImpl>> {
        self.props.base().clip()
    }

    pub fn clip_to_bounds(&self) -> bool {
        self.props.base().clip_to_bounds()
    }

    /// The offset of the visual, with its WinUI `RelativeOffsetAdjustment`
    /// applied (the part of the size of the parent it adds).
    pub fn offset(&self) -> Vector3D {
        self.effective_offset()
    }

    pub fn translation(&self) -> Vector3D {
        self.props.base().translation()
    }

    /// The size of the visual, with its WinUI `RelativeSizeAdjustment`
    /// applied (the part of the size of the parent it adds): what is
    /// rendered and clipped.
    pub fn size(&self) -> Vector {
        self.effective_size()
    }

    pub fn anchor_point(&self) -> Vector {
        self.props.base().anchor_point()
    }

    pub fn center_point(&self) -> Vector3D {
        self.props.base().center_point()
    }

    pub fn rotation_angle(&self) -> f32 {
        self.props.base().rotation_angle()
    }

    pub fn orientation(&self) -> Quaternion {
        self.props.base().orientation()
    }

    pub fn scale(&self) -> Vector3D {
        self.props.base().scale()
    }

    pub fn transform_matrix(&self) -> Matrix {
        self.props.base().transform_matrix()
    }

    pub fn adorner_is_clipped(&self) -> bool {
        self.props.base().adorner_is_clipped()
    }

    pub(super) fn adorned_place(&self) -> AdornedPlace {
        self.props.base().adorned_place()
    }

    pub fn opacity_mask_brush(&self) -> Option<Rc<dyn IBrush>> {
        self.props.base().opacity_mask_brush().map(|brush| brush.value)
    }

    pub fn effect(&self) -> Option<std::sync::Arc<dyn IImmutableEffect>> {
        self.props.base().effect()
    }

    /// The effect applied to what is drawn behind the visual.
    pub fn backdrop_effect(&self) -> Option<std::sync::Arc<dyn IImmutableEffect>> {
        self.props.base().backdrop_effect()
    }

    pub fn backdrop_effect_bounds_source(&self) -> crate::media::BackdropEffectBoundsSource {
        self.props.base().backdrop_effect_bounds_source()
    }

    pub fn backdrop_effect_cache(&self) -> crate::media::BackdropEffectCache {
        self.props.base().backdrop_effect_cache()
    }

    /// Whether the visual draws a backdrop effect in its layout rect.
    pub(crate) fn has_layout_bounds_backdrop(&self) -> bool {
        self.has_backdrop_effect()
            && self.backdrop_effect_bounds_source() == crate::media::BackdropEffectBoundsSource::Layout
    }

    /// The bounds the backdrop effect is drawn in, in the visual's own space.
    pub(crate) fn backdrop_effect_bounds(&self) -> Option<LtrbRect> {
        match self.backdrop_effect_bounds_source() {
            crate::media::BackdropEffectBoundsSource::Layout => {
                let size = self.size();
                Some(LtrbRect::new(0.0, 0.0, size.x, size.y))
            }
            crate::media::BackdropEffectBoundsSource::Subtree => self.sub_tree_bounds.get(),
        }
        .and_then(LtrbRect::null_if_zero_size)
    }

    pub fn render_options(&self) -> RenderOptions {
        self.props.base().render_options()
    }

    pub fn text_options(&self) -> TextOptions {
        self.props.base().text_options()
    }

    // --- ServerCompositionVisual.cs ------------------------------------------

    pub fn on_cache_mode_state_changed(&self) {
        if let Some(cache) = self.cache() {
            cache.invalidate_properties();
        }
        self.invalidate_content();
    }

    /// The content cuts what is under the visual in another shape than before
    /// ([`IServerVisualContent::push_clip_to_bounds`]): a visual that clips is drawn again with
    /// all that is under it. The bounds of the clip, which the visual compares itself, may be
    /// the same (not from upstream; docs/porting/desktop-performance.md, section 9.137).
    pub fn clip_shape_changed(&self) {
        if self.clip_to_bounds() {
            self.trigger_composition_fields_dirty();
        }
    }

    fn render_core(&self, context: &mut ServerVisualRenderContext<'_>, current_transformed_clip: LtrbRect) {
        self.content.render_core(self, context, current_transformed_clip);
    }

    /// `DeserializeChangesCore` of the container visual class: what the
    /// concrete classes call as their base.
    pub fn base_deserialize_changes_core(&self, reader: &mut BatchStreamReader<'_>, committed_at: Duration) {
        self.props.deserialize_changes_core(self, reader, committed_at);
    }
}

impl ServerCompositionVisualHooks for ServerCompositionVisual {
    fn on_fields_deserialized(
        &self,
        changed: crate::generated::CompositionVisualChangedFields,
    ) {
        self.on_fields_deserialized_core(changed);
    }

    fn on_root_changing(&self) {
        if let (Some(root), Some(this)) = (self.root(), self.rc()) {
            root.remove_visual(&this);
            self.content.on_detached_from_root(self, &root);
        }
    }

    fn on_root_changed(&self) {
        if let (Some(root), Some(this)) = (self.root(), self.rc()) {
            root.add_visual(&this);
            self.content.on_attached_to_root(self, &root);
            self.adorner_helper_attached_to_root();
        }
        if let Some(cache) = self.cache() {
            cache.free_resources();
        }
    }

    fn on_parent_changing(&self) {
        self.on_parent_changing_core();
    }

    fn on_parent_changed(&self) {
        self.on_parent_changed_core();
    }

    fn on_adorned_visual_changing(&self) {
        self.on_adorned_visual_changing_core();
    }

    fn on_adorned_visual_changed(&self) {
        self.on_adorned_visual_changed_core();
    }

    fn on_adorned_place_changed(&self) {
        self.adorner_helper_enqueue_for_adorner_update();
    }

    fn on_cache_mode_changing(&self) {
        if let (Some(cache_mode), Some(this)) = (self.cache_mode(), self.rc()) {
            cache_mode.unsubscribe(&this);
        }
        if let Some(cache) = self.cache.take() {
            cache.free_resources();
        }
    }

    fn on_composition_clip_changing(&self) {
        self.observe_composition_clip(false);
    }

    fn on_composition_clip_changed(&self) {
        self.observe_composition_clip(true);
    }

    fn on_opacity_mask_brush_changing(&self) {
        self.observe_opacity_mask(false);
    }

    fn on_opacity_mask_brush_changed(&self) {
        self.observe_opacity_mask(true);
    }

    fn on_parent_for_transform_changing(&self) {
        self.on_parent_for_transform_changing_core();
    }

    fn on_parent_for_transform_changed(&self) {
        self.on_parent_for_transform_changed_core();
    }

    fn on_cache_mode_changed(&self) {
        if self.is_kept_surface_tracked() {
            if let Some(root) = self.root() {
                root.remove_kept_surface(self);
            }
        }
        let cache_mode = self.cache_mode();
        self.cache.set(cache_mode.as_ref().map(|mode| ServerCompositionVisualCache::new(self.this.clone(), mode.clone())));
        if let (Some(cache_mode), Some(this)) = (cache_mode, self.rc()) {
            cache_mode.subscribe(&this);
        }
        self.on_cache_mode_state_changed();
    }
}

impl ServerCompositionContainerVisualHooks for ServerCompositionVisual {}

impl IServerPropertyHost for ServerCompositionVisual {
    fn server_compositor(&self) -> Option<Rc<ServerCompositor>> {
        self.object.compositor()
    }

    fn set_value(&self, property: &'static CompositionProperty, change: ServerValueChange<'_>) {
        self.object.set_value(property, change);
    }
}

impl IServerAnimatedPropertyHost for ServerCompositionVisual {
    fn set_animated_value(
        &self,
        property: &'static CompositionProperty,
        current_value: ExpressionVariant,
        committed_at: Duration,
        animation: Rc<dyn IAnimationInstance>,
    ) {
        self.object.set_animated_value(property, current_value, committed_at, animation);
    }

    fn remove_animation_for_property(&self, property: &'static CompositionProperty) {
        self.object.remove_animation_for_property(property);
    }

    fn notify_animated_value_changed(&self, property: &'static CompositionProperty) {
        self.notify_animated_value_changed_core(property);
    }
}

impl IAnimatedServerObject for ServerCompositionVisual {
    fn server_object(&self) -> &ServerObject {
        &self.object
    }

    fn get_composition_property(&self, field_name: &str) -> Option<&'static CompositionProperty> {
        self.content.get_composition_property(field_name)
    }

    fn as_server_object_dyn(&self) -> &dyn IServerObject {
        self
    }
}

impl IExpressionObject for ServerCompositionVisual {
    fn get_property(&self, name: &str) -> ExpressionVariant {
        self.object.get_property(name)
    }
}

impl IServerRenderResourceObserver for ServerCompositionVisual {
    fn dependency_queued_invalidate(&self, sender: &dyn IServerRenderResource) {
        // The WinUI clip object is observed by the visual itself; every
        // other render resource by its content.
        if self.is_composition_clip(sender) {
            self.composition_clip_changed();
            return;
        }
        // The content may paint with the same brush, and hears of it too.
        if self.is_opacity_mask(sender) {
            self.opacity_mask_changed();
        }
        self.content.dependency_queued_invalidate(self);
    }
}

impl IServerObject for ServerCompositionVisual {
    fn deserialize_changes_core(&self, reader: &mut BatchStreamReader<'_>, committed_at: Duration) {
        self.content.deserialize_changes_core(self, reader, committed_at);
    }

    /// Releases what the visual holds. Upstream the garbage collector
    /// reclaims a server visual once nothing refers to it; here the UI
    /// thread disposes it by id, and the references that would keep a
    /// cycle alive are dropped without notifications.
    fn dispose(&self) {
        if self.disposed.replace(true) {
            return;
        }
        self.content.dispose(self);
        if let (Some(root), Some(this)) = (self.root(), self.rc()) {
            root.remove_visual(&this);
        }
        if let (Some(cache_mode), Some(this)) = (self.cache_mode(), self.rc()) {
            cache_mode.unsubscribe(&this);
        }
        self.observe_composition_clip(false);
        self.observe_opacity_mask(false);
        self.winui_members_dispose();
        // Deviation (DEVIATIONS.md, Server composition visuals): an adorner
        // is subscribed to the transforms of the visual it adorns; upstream's
        // delegate keeps the adorner with the adorned visual until the
        // adorner is given another one. The entry here is a weak reference,
        // which keeps the memory of the adorner, and the visual it adorns
        // outlives it (a control every focus adorner it ever had): the entry
        // goes with the adorner.
        if let Some(adorned) = self.adorned_visual() {
            if !adorned.disposed.get() {
                adorned.att_helper_unsubscribe_from_act_notification(&self.adorned_visual_act_subscription_action());
            }
        }
        if let Some(cache) = self.cache.take() {
            cache.free_resources();
        }
        if let (Some(parent), Some(bounds)) = (self.parent(), self.transformed_sub_tree_bounds.get()) {
            if !parent.disposed.get() {
                parent.add_extra_dirty_rect(bounds);
            }
        }
        ServerCompositionVisualProps::id_of_root_property().set_field(self, None);
        ServerCompositionVisualProps::id_of_parent_property().set_field(self, None);
        ServerCompositionVisualProps::id_of_adorned_visual_property().set_field(self, None);
        ServerCompositionVisualProps::id_of_cache_mode_property().set_field(self, None);
        ServerCompositionVisualProps::id_of_composition_clip_property().set_field(self, None);
        ServerCompositionVisualProps::id_of_effect_property().set_field(self, None);
        ServerCompositionVisualProps::id_of_opacity_mask_brush_property().set_field(self, None);
    }

    fn release_gpu_resources(&self, _context_reset: bool) {
        if let Some(cache) = self.cache() {
            cache.free_resources();
        }
        self.content.release_gpu_resources();
    }

    fn get_props(&self, type_id: TypeId) -> Option<&dyn Any> {
        self.props.find_props(type_id).or_else(|| self.content.find_props(type_id))
    }

    fn as_animated(self: Rc<Self>) -> Option<Rc<dyn IAnimatedServerObject>> {
        Some(self)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn into_any_rc(self: Rc<Self>) -> Rc<dyn Any> {
        self
    }
}

/// The content of a plain container visual: nothing of its own.
pub struct ServerCompositionContainerVisual;

impl IServerVisualContent for ServerCompositionContainerVisual {
    fn own_drawing(&self) -> OwnDrawing {
        OwnDrawing::Nothing
    }

    fn draws_by_size(&self) -> bool {
        false
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
