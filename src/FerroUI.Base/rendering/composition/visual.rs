//! `CompositionVisual`.
//!
//! Upstream this is the root of a class hierarchy
//! (`CompositionContainerVisual`, `CompositionDrawListVisual`,
//! `CompositionSolidColorVisual`, ...). Here every visual is one
//! [`CompositionVisual`] behind an `Rc`: the members of the abstract class
//! and of the container class (which every concrete class derives from),
//! plus a [`CompositionVisualKind`] that holds what the concrete class
//! adds. The concrete classes are typed handles around the same `Rc`
//! (`CompositionDrawListVisual`, `CompositionSolidColorVisual`, ...).

use crate::media::{BrushCompositionExt, CompositionResourceExt};
use super::animations::{ICompositionAnimation, ICompositionAnimationBase, ImplicitAnimationCollection};
use super::composition_custom_visual::CustomVisualData;
use super::composition_draw_list_visual::DrawListData;
use super::composition_object::ICompositionObjectAnimations;
use super::drawing::brush_get_server_resource;
use super::expressions::ExpressionVariant;
use super::generated::{
    CompositionContainerVisualHooks, CompositionContainerVisualProps, CompositionSolidColorVisualProps,
    CompositionSurfaceVisualProps, CompositionVisualHooks, CompositionVisualProps,
    ServerCompositionContainerVisualProps, ShapeVisualProps, SpriteVisualProps,
};
use super::generated::{LayerVisualProps, RedirectVisualProps};
use super::hit_testing::CompositionHitTestAabbTree;
use super::server::{
    CompositionProperty, IServerVisualContent, ReadbackData, ServerCompositionVisual,
    ServerCompositionVisualCollection, ServerObjectId, VisualReadback,
};
use super::transport::{BatchStreamWriter, IRegisterForSerialization};
use super::{
    AdornedPlace, AsCompositionObject, CompositionBitmapCache, CompositionClip, CompositionObject, CompositionTarget,
    CompositionVisualCollection, Compositor, ICompositionObject, ICompositionObjectHost, ICompositorSerializable,
    PendingAnimations,
};
use crate::media::{BrushExtensions, Geometry, IBrush, IImmutableEffect, IntersectionResult, RenderOptions, TextOptions};
use crate::numerics::Quaternion;
use crate::platform::IGeometryImpl;
use crate::utilities::OptionCell;
use crate::{Matrix, Point, Ref, Vector, Vector3D};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;

/// What the concrete class of a visual adds to [`CompositionVisual`].
pub(crate) enum CompositionVisualKind {
    Container(CompositionContainerVisualProps),
    DrawList(DrawListData),
    SolidColor(CompositionSolidColorVisualProps),
    Surface(CompositionSurfaceVisualProps),
    Custom(CustomVisualData),
    /// The WinUI `SpriteVisual`.
    Sprite(SpriteVisualProps),
    /// The WinUI `ShapeVisual`.
    Shape(ShapeVisualProps),
    /// The WinUI `LayerVisual`.
    Layer(LayerVisualProps),
    /// The WinUI `RedirectVisual`.
    Redirect(RedirectVisualProps),
}

/// A node of the composition visual tree.
pub struct CompositionVisual {
    pub(super) this: Weak<CompositionVisual>,
    object: CompositionObject,
    pub(super) kind: CompositionVisualKind,
    children: Rc<CompositionVisualCollection>,
    /// The index of the children for hit testing, which a visual with fewer
    /// than `HIT_TEST_AABB_TREE_THRESHOLD` children does not have: boxed, so
    /// that such a visual (nearly every visual) is not the larger for it.
    pub(super) hit_test_children: RefCell<Option<Box<CompositionHitTestAabbTree>>>,
    opacity_mask: RefCell<Option<Rc<dyn IBrush>>>,
    pub(super) custom_hit_test_count_in_sub_tree: Cell<i32>,
    /// True while a registered [`ICompositionSimulation`](super::ICompositionSimulation)
    /// owns this visual's composition-layer effect so UI repaints do not clobber it.
    pub(super) simulation_effect_override: Cell<bool>,
    /// Only the explicitly simulated fields are protected from framework synchronization.
    pub(super) simulation_property_overrides: Cell<u8>,
    /// Allocated only for UI visuals claimed by a simulation, never on ordinary visuals.
    pub(super) simulation_property_baselines: OptionCell<Box<super::simulation_lease::SimulationPropertyState>>,
    tag: RefCell<Option<Rc<dyn Any>>>,
    readback: Arc<VisualReadback>,
}

macro_rules! visual_value_properties {
    ($($(#[$meta:meta])* $get:ident / $set:ident : $ty:ty;)*) => {
        impl CompositionVisual {$(
            $(#[$meta])*
            pub fn $get(&self) -> $ty {
                self.visual_props().$get()
            }

            pub fn $set(&self, value: $ty) {
                self.visual_props().$set(self, value)
            }
        )*}
    };
}

visual_value_properties! {
    visible / set_visible: bool;
    opacity / set_opacity: f32;
    /// The geometry the visual is clipped with.
    clip / set_clip: Option<Arc<dyn IGeometryImpl>>;
    clip_to_bounds / set_clip_to_bounds: bool;
    offset / set_offset: Vector3D;
    translation / set_translation: Vector3D;
    size / set_size: Vector;
    anchor_point / set_anchor_point: Vector;
    center_point / set_center_point: Vector3D;
    rotation_angle / set_rotation_angle: f32;
    orientation / set_orientation: Quaternion;
    scale / set_scale: Vector3D;
    transform_matrix / set_transform_matrix: Matrix;
    /// Whether the adorner is clipped by the clips of the adorned visual
    /// and its ancestors.
    adorner_is_clipped / set_adorner_is_clipped: bool;
    effect / set_effect: Option<std::sync::Arc<dyn IImmutableEffect>>;
    /// The effect applied to what is drawn behind the visual.
    backdrop_effect / set_backdrop_effect: Option<std::sync::Arc<dyn IImmutableEffect>>;
    backdrop_effect_bounds_source / set_backdrop_effect_bounds_source: crate::media::BackdropEffectBoundsSource;
    backdrop_effect_cache / set_backdrop_effect_cache: crate::media::BackdropEffectCache;
    render_options / set_render_options: RenderOptions;
    text_options / set_text_options: TextOptions;
}

impl CompositionVisual {
    /// Creates a visual of the given kind. `content` creates the concrete
    /// class of the server-side visual, on the render thread.
    pub(crate) fn create(
        compositor: &Rc<Compositor>,
        kind: CompositionVisualKind,
        content: impl FnOnce() -> Box<dyn IServerVisualContent> + Send + 'static,
    ) -> Rc<CompositionVisual> {
        Self::create_with(compositor, kind, content, |_| {})
    }

    /// [`create`](Self::create), with `created` called on the render
    /// thread right after the server-side visual has been created.
    pub(crate) fn create_with(
        compositor: &Rc<Compositor>,
        kind: CompositionVisualKind,
        content: impl FnOnce() -> Box<dyn IServerVisualContent> + Send + 'static,
        created: impl FnOnce(&Rc<ServerCompositionVisual>) + Send + 'static,
    ) -> Rc<CompositionVisual> {
        let children_server =
            compositor.create_server_object(|compositor, _| ServerCompositionVisualCollection::new(compositor));
        let readback = Arc::new(VisualReadback::new());
        let server_readback = readback.clone();
        let server = compositor.create_server_object(move |compositor, _| {
            let visual = ServerCompositionVisual::new(
                compositor,
                compositor.get::<ServerCompositionVisualCollection>(children_server),
                server_readback,
                content(),
            );
            created(&visual);
            visual
        });
        let visual = Rc::new_cyclic(|this: &Weak<CompositionVisual>| CompositionVisual {
            this: this.clone(),
            object: CompositionObject::new(compositor, Some(server)),
            kind,
            children: CompositionVisualCollection::new(compositor, this.clone(), children_server),
            hit_test_children: RefCell::new(None),
            opacity_mask: RefCell::new(None),
            custom_hit_test_count_in_sub_tree: Cell::new(0),
            simulation_effect_override: Cell::new(false),
            simulation_property_overrides: Cell::new(0),
            simulation_property_baselines: OptionCell::new(),
            tag: RefCell::new(None),
            readback,
        });
        visual.initialize_defaults();
        visual
    }

    /// Whether a registered composition simulation currently owns `effect`.
    #[inline]
    pub(crate) fn has_simulation_effect_override(&self) -> bool {
        self.simulation_effect_override.get()
    }

    /// Marks whether a registered composition simulation owns `effect`.
    #[inline]
    pub(crate) fn set_simulation_effect_override(&self, active: bool) {
        self.simulation_effect_override.set(active);
    }

    pub(crate) const SIMULATION_OFFSET: u8 = 1 << 0;
    pub(crate) const SIMULATION_TRANSLATION: u8 = 1 << 1;
    pub(crate) const SIMULATION_ROTATION: u8 = 1 << 2;
    pub(crate) const SIMULATION_SCALE: u8 = 1 << 3;
    pub(crate) const SIMULATION_CENTER: u8 = 1 << 4;
    pub(crate) const SIMULATION_OPACITY: u8 = 1 << 5;

    #[inline]
    pub(crate) fn has_simulation_override(&self, property: u8) -> bool {
        self.simulation_property_overrides.get() & property != 0
    }

    /// Claims only supplied UI visual properties. Capture each handoff value on its first
    /// write, so adding another property later does not restore an obsolete baseline.
    pub(crate) fn claim_simulation_property_overrides(&self, patch: &super::SimulationVisualPatch) {
        // The unleased compatibility API is one owner; independent simulations
        // use SimulationVisualLease to avoid releasing each other's fields.
        self.claim_simulation_properties(patch, 0);
    }

    fn initialize_defaults(&self) {
        match &self.kind {
            CompositionVisualKind::Container(props) => props.initialize_defaults(self),
            CompositionVisualKind::DrawList(data) => data.initialize_defaults(self),
            CompositionVisualKind::SolidColor(props) => props.initialize_defaults(self),
            CompositionVisualKind::Surface(props) => props.initialize_defaults(self),
            CompositionVisualKind::Custom(data) => data.props().initialize_defaults(self),
            CompositionVisualKind::Sprite(props) => props.initialize_defaults(self),
            CompositionVisualKind::Shape(props) => props.initialize_defaults(self),
            CompositionVisualKind::Layer(props) => props.initialize_defaults(self),
            CompositionVisualKind::Redirect(props) => props.initialize_defaults(self),
        }
    }

    pub(super) fn container_props(&self) -> &CompositionContainerVisualProps {
        match &self.kind {
            CompositionVisualKind::Container(props) => props,
            CompositionVisualKind::DrawList(data) => data.props(),
            CompositionVisualKind::SolidColor(props) => props.base(),
            CompositionVisualKind::Surface(props) => props.base(),
            CompositionVisualKind::Custom(data) => data.props(),
            CompositionVisualKind::Sprite(props) => props.base(),
            CompositionVisualKind::Shape(props) => props.base(),
            CompositionVisualKind::Layer(props) => props.base(),
            CompositionVisualKind::Redirect(props) => props.base(),
        }
    }

    /// The generated properties of the visual class.
    pub fn visual_props(&self) -> &CompositionVisualProps {
        self.container_props().base()
    }

    pub fn compositor(&self) -> &Rc<Compositor> {
        self.object.compositor()
    }

    /// The embedded `CompositionObject`.
    pub fn object(&self) -> &CompositionObject {
        &self.object
    }

    /// The collection of implicit animations attached to this object.
    pub fn implicit_animations(&self) -> Option<Rc<ImplicitAnimationCollection>> {
        self.object.implicit_animations()
    }

    pub fn set_implicit_animations(&self, value: Option<Rc<ImplicitAnimationCollection>>) {
        self.object.set_implicit_animations(value)
    }

    /// The id of the server-side visual.
    pub fn server(&self) -> ServerObjectId {
        self.object.required_server()
    }

    pub fn is_disposed(&self) -> bool {
        self.object.is_disposed()
    }

    pub fn dispose(&self) {
        self.set_opacity_mask(None);
        self.object.dispose();
    }

    /// The children of the visual.
    pub fn children(&self) -> &Rc<CompositionVisualCollection> {
        &self.children
    }

    // --- generated reference properties, typed --------------------------------

    /// The composition target the visual is attached to.
    /// Whether the visual is the composition visual kept for a visual that left its visual tree
    /// (docs/porting/desktop-performance.md, section 9.32).
    pub(crate) fn is_departed(&self) -> bool {
        matches!(&self.kind, CompositionVisualKind::DrawList(data) if data.is_departed())
    }

    /// Whether a hit test passes through the visual to its children, in the coordinates of its
    /// parent (docs/porting/desktop-performance.md, section 9.41): it was created for a visual
    /// that was shown without a composition visual, and no frame was rendered with it yet. A
    /// hit test reads where the composition visuals were in the last frame, and in that frame
    /// what is under this one was a child of the one above it.
    pub(crate) fn hit_tests_through(&self) -> bool {
        self.visual_props().has_root() && self.is_shown_through_unread()
    }

    /// Whether the visual was created for a visual that was shown without a composition
    /// visual and no frame that a hit test reads was rendered with it (section 9.41).
    pub(crate) fn is_shown_through_unread(&self) -> bool {
        matches!(&self.kind, CompositionVisualKind::DrawList(data) if data.is_shown_through())
            && self.readback_revision(self.compositor().readback().read_revision()).is_none()
    }

    pub fn root(&self) -> Option<Rc<CompositionTarget>> {
        self.visual_props().root().and_then(|o| o.into_any_rc().downcast::<CompositionTarget>().ok())
    }

    pub(crate) fn set_root(&self, value: Option<Rc<CompositionTarget>>) {
        self.visual_props().set_root(self, value.map(|v| v as Rc<dyn ICompositionObject>));
    }

    pub fn parent(&self) -> Option<Rc<CompositionVisual>> {
        self.visual_props().parent().and_then(|o| o.into_any_rc().downcast::<CompositionVisual>().ok())
    }

    pub(crate) fn set_parent(&self, value: Option<Rc<CompositionVisual>>) {
        self.visual_props().set_parent(self, value.map(|v| v as Rc<dyn ICompositionObject>));
    }

    /// The visual this visual is an adorner of: its transform follows that
    /// visual.
    ///
    /// An adorner of the visual tree follows a visual that may have no composition visual of its own. That gets one here, as it does where
    /// it is asked for its composition visual.
    pub fn adorned_visual(&self) -> Option<Rc<CompositionVisual>> {
        if let Some(adorner) = self.adorner_that_follows() {
            let adorned = adorner.presentation_source()?.renderer().adorned_by(&adorner)?;
            return adorned.composition_visual().map(|visual| (*visual).clone());
        }
        self.visual_props().adorned_visual().and_then(|o| o.into_any_rc().downcast::<CompositionVisual>().ok())
    }

    pub fn set_adorned_visual(&self, value: Option<Rc<CompositionVisual>>) {
        if let Some(adorner) = self.adorner_that_follows() {
            adorner.follow(None);
        }
        self.show_over(value.as_ref(), AdornedPlace::Itself);
    }

    /// Shows the visual over `adorned`, or over what is at `place` in it.
    pub(crate) fn show_over(&self, adorned: Option<&Rc<CompositionVisual>>, place: AdornedPlace) {
        let props = self.visual_props();
        props.set_adorned_visual(self, adorned.map(|visual| visual.clone() as Rc<dyn ICompositionObject>));
        props.set_adorned_place(self, place);
    }

    /// The visual of the tree this visual shows, when it is an adorner that follows another one of the tree.
    fn adorner_that_follows(&self) -> Option<Ref<crate::Visual>> {
        match &self.kind {
            CompositionVisualKind::DrawList(data) => data.adorner_that_follows(),
            _ => None,
        }
    }

    pub fn cache_mode(&self) -> Option<Rc<CompositionBitmapCache>> {
        self.visual_props().cache_mode().and_then(|o| o.into_any_rc().downcast::<CompositionBitmapCache>().ok())
    }

    pub fn set_cache_mode(&self, value: Option<Rc<CompositionBitmapCache>>) {
        self.visual_props().set_cache_mode(self, value.map(|v| v as Rc<dyn ICompositionObject>));
    }

    /// The WinUI clip of the visual (`Visual.Clip`): an
    /// [`InsetClip`](super::InsetClip) or a
    /// [`RectangleClip`](super::RectangleClip), applied in the coordinates
    /// of the visual, after its transform, to its content and children.
    ///
    /// Deviation (winui-composition.md): WinUI names it `Clip`; here `clip`
    /// is the geometry clip of the upstream compositor, so the WinUI member
    /// is `composition_clip`. Both may be set; the visible area is their
    /// intersection.
    pub fn composition_clip(&self) -> Option<Rc<CompositionClip>> {
        self.visual_props().composition_clip().and_then(|o| o.into_any_rc().downcast::<CompositionClip>().ok())
    }

    pub fn set_composition_clip(&self, value: Option<Rc<CompositionClip>>) {
        self.visual_props().set_composition_clip(self, value.map(|v| v as Rc<dyn ICompositionObject>));
    }

    // --- Visual.cs ---------------------------------------------------------------

    pub fn disable_sub_tree_bounds_hit_test_optimization(&self) -> bool {
        self.custom_hit_test_count_in_sub_tree.get() != 0
    }

    pub fn opacity_mask(&self) -> Option<Rc<dyn IBrush>> {
        self.opacity_mask.borrow().clone()
    }

    pub fn set_opacity_mask(&self, value: Option<Rc<dyn IBrush>>) {
        let current = self.opacity_mask.borrow().clone();
        let same = match (&current, &value) {
            (Some(a), Some(b)) => std::ptr::addr_eq(Rc::as_ptr(a), Rc::as_ptr(b)),
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }

        let compositor = self.compositor().clone();
        // A brush of the composition has its server object already, and is
        // refused before anything changes when it is of another compositor
        // (not from upstream, which takes no such brush here).
        let composed = value.as_ref().filter(|brush| brush.as_composition_brush().is_some());
        let composed = crate::unless_refused!(brush_get_server_resource(composed, Some(&compositor)), return);
        // Release the previous compositor-resource based brush
        if let Some(old) = &current {
            if let Some(resource) = old.as_composition_render_resource() {
                resource.release_on_compositor(&compositor);
                *self.opacity_mask.borrow_mut() = None;
                self.visual_props().set_opacity_mask_brush_transport_field(self, None);
            }
        }

        match &value {
            Some(brush) if brush.as_composition_render_resource().is_some() => {
                if let Some(resource) = brush.as_composition_render_resource() {
                    resource.add_ref_on_compositor(&compositor);
                }
                let transport = brush_get_server_resource(Some(brush), Some(&compositor));
                self.visual_props().set_opacity_mask_brush_transport_field(self, transport);
                *self.opacity_mask.borrow_mut() = value;
            }
            _ => {
                let transport = composed.or_else(|| {
                    value.as_ref().map(|brush| {
                        let immutable: Rc<dyn IBrush> = BrushExtensions::to_immutable(brush);
                        super::transport::BatchResource::Value(immutable)
                    })
                });
                *self.opacity_mask.borrow_mut() = value;
                self.visual_props().set_opacity_mask_brush_transport_field(self, transport);
            }
        }
    }

    /// The revision of the readback this visual has at `read_revision`, read without copying the
    /// readback: a hit-test tree compares it with the revision it last read (desktop-performance.md,
    /// section 9.6).
    pub(crate) fn readback_revision(&self, read_revision: u64) -> Option<u64> {
        self.readback.readback_revision(read_revision)
    }

    /// The [`VisualReadback::key`] of the readback of this visual: what the readback pass lists
    /// the visual by when it writes it.
    pub(crate) fn readback_key(&self) -> usize {
        self.readback.key()
    }

    /// The data the server wrote back for this visual, if it is valid for
    /// the current read revision.
    pub fn try_get_valid_readback(&self) -> Option<ReadbackData> {
        let root = self.root()?;

        let indices = self.compositor().readback().clone();
        let readback = self.readback.get_readback(indices.read_revision())?;

        // CompositionVisual wasn't visible or wasn't even attached to the composition target during the lat frame
        if !readback.visible || readback.target_id != root.id() {
            return None;
        }

        Some(readback)
    }

    pub fn tag(&self) -> Option<Rc<dyn Any>> {
        self.tag.borrow().clone()
    }

    pub fn set_tag(&self, value: Option<Rc<dyn Any>>) {
        *self.tag.borrow_mut() = value;
    }

    /// Whether the content of the visual is hit at a point in its own
    /// coordinates.
    pub fn hit_test(&self, point: Point) -> bool {
        match &self.kind {
            CompositionVisualKind::DrawList(data) => data.hit_test(point),
            _ => true,
        }
    }

    /// How the content of the visual intersects a geometry in its own
    /// coordinates.
    pub fn hit_test_geometry(&self, geometry: &Ref<Geometry>) -> IntersectionResult {
        match &self.kind {
            CompositionVisualKind::DrawList(data) => data.hit_test_geometry(geometry),
            _ => IntersectionResult::Intersects,
        }
    }

    fn serialize_changes_core(&self, writer: &mut BatchStreamWriter<'_>) {
        match &self.kind {
            CompositionVisualKind::Container(props) => props.serialize_changes_core(self, writer),
            CompositionVisualKind::DrawList(data) => data.serialize_changes_core(self, writer),
            CompositionVisualKind::SolidColor(props) => props.serialize_changes_core(self, writer),
            CompositionVisualKind::Surface(props) => props.serialize_changes_core(self, writer),
            CompositionVisualKind::Custom(data) => data.props().serialize_changes_core(self, writer),
            CompositionVisualKind::Sprite(props) => props.serialize_changes_core(self, writer),
            CompositionVisualKind::Shape(props) => props.serialize_changes_core(self, writer),
            CompositionVisualKind::Layer(props) => props.serialize_changes_core(self, writer),
            CompositionVisualKind::Redirect(props) => props.serialize_changes_core(self, writer),
        }
    }
}

impl CompositionVisualHooks for CompositionVisual {
    fn on_animated_property_assigned(&self, property_name: &str) {
        self.object.note_animation_property_assigned(property_name);
    }

    fn on_root_changed(&self) {
        // OnRootChangedCore of the container visual.
        let root = self.root();
        // By index, as the original enumerates the list: no copy of the
        // children for every visual of a subtree that is attached or detached.
        let mut index = 0;
        while index < self.children.count() {
            self.children.get(index).set_root(root.clone());
            index += 1;
        }
    }

    fn on_parent_changing(&self) {
        // Propagate the blight
        let count = self.custom_hit_test_count_in_sub_tree.get();
        if count != 0 {
            let mut parent = self.parent();
            while let Some(p) = parent {
                p.custom_hit_test_count_in_sub_tree.set(p.custom_hit_test_count_in_sub_tree.get() - count);
                parent = p.parent();
            }
        }
    }

    fn on_parent_changed(&self) {
        self.set_root(self.parent().and_then(|parent| parent.root()));

        // Propagate the blight
        let count = self.custom_hit_test_count_in_sub_tree.get();
        if count != 0 {
            let mut parent = self.parent();
            while let Some(p) = parent {
                p.custom_hit_test_count_in_sub_tree.set(p.custom_hit_test_count_in_sub_tree.get() + count);
                parent = p.parent();
            }
        }
    }
}

impl CompositionContainerVisualHooks for CompositionVisual {}

impl IRegisterForSerialization for CompositionVisual {
    fn register_for_serialization(&self) {
        self.object
            .register_for_serialization(|| self.this.upgrade().map(|this| this as Rc<dyn ICompositorSerializable>));
    }
}

impl ICompositionObjectHost for CompositionVisual {
    fn server(&self) -> ServerObjectId {
        self.object.required_server()
    }

    fn pending_animations(&self) -> &PendingAnimations {
        self.object.pending_animations()
    }

    fn implicit_animation(&self, property_name: &str) -> Option<Rc<dyn ICompositionAnimationBase>> {
        self.object.implicit_animation(property_name)
    }

    fn start_animation_group(
        &self,
        grp: &Rc<dyn ICompositionAnimationBase>,
        target: &str,
        final_value: ExpressionVariant,
    ) -> bool {
        self.start_animation_group_for(&**grp, target, final_value)
    }
}

impl ICompositionObjectAnimations for CompositionVisual {
    fn try_start_animation(
        &self,
        property_name: &str,
        animation: &dyn ICompositionAnimation,
        final_value: Option<ExpressionVariant>,
    ) -> bool {
        match &self.kind {
            CompositionVisualKind::Container(props) => props.start_animation(self, property_name, animation, final_value),
            CompositionVisualKind::DrawList(data) => {
                data.props().start_animation(self, property_name, animation, final_value)
            }
            CompositionVisualKind::SolidColor(props) => props.start_animation(self, property_name, animation, final_value),
            CompositionVisualKind::Surface(props) => props.start_animation(self, property_name, animation, final_value),
            CompositionVisualKind::Custom(data) => {
                data.props().start_animation(self, property_name, animation, final_value)
            }
            CompositionVisualKind::Sprite(props) => props.start_animation(self, property_name, animation, final_value),
            CompositionVisualKind::Shape(props) => props.start_animation(self, property_name, animation, final_value),
            CompositionVisualKind::Layer(props) => props.start_animation(self, property_name, animation, final_value),
            CompositionVisualKind::Redirect(props) => props.start_animation(self, property_name, animation, final_value),
        }
    }

    fn get_composition_property(&self, property_name: &str) -> Option<&'static CompositionProperty> {
        match &self.kind {
            CompositionVisualKind::SolidColor(_) => {
                super::generated::ServerCompositionSolidColorVisualProps::get_composition_property(property_name)
                    .or_else(|| ServerCompositionContainerVisualProps::get_composition_property(property_name))
            }
            _ => ServerCompositionContainerVisualProps::get_composition_property(property_name),
        }
    }

    fn composition_object(&self) -> &CompositionObject {
        &self.object
    }
}

impl AsCompositionObject for CompositionVisual {
    fn as_composition_object(&self) -> &CompositionObject {
        &self.object
    }

    fn composition_type_name(&self) -> &'static str {
        match &self.kind {
            CompositionVisualKind::Container(_) => "CompositionContainerVisual",
            CompositionVisualKind::DrawList(_) => "CompositionDrawListVisual",
            CompositionVisualKind::SolidColor(_) => "CompositionSolidColorVisual",
            CompositionVisualKind::Surface(_) => "CompositionSurfaceVisual",
            CompositionVisualKind::Custom(_) => "CompositionCustomVisual",
            CompositionVisualKind::Sprite(_) => "SpriteVisual",
            CompositionVisualKind::Shape(_) => "ShapeVisual",
            CompositionVisualKind::Layer(_) => "LayerVisual",
            CompositionVisualKind::Redirect(_) => "RedirectVisual",
        }
    }
}

impl ICompositionObject for CompositionVisual {
    fn server(&self) -> ServerObjectId {
        self.object.required_server()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn into_any_rc(self: Rc<Self>) -> Rc<dyn Any> {
        self
    }
}

impl ICompositorSerializable for CompositionVisual {
    fn try_get_server(&self, c: &Compositor) -> Option<ServerObjectId> {
        self.object.try_get_server(c)
    }

    fn serialize_changes(&self, c: &Compositor, writer: &mut BatchStreamWriter<'_>) {
        self.object.begin_serialize_changes(c);
        self.serialize_changes_core(writer);
    }
}

#[cfg(test)]
mod simulation_ownership_tests {
    use super::CompositionVisual;
    use crate::numerics::Vector3;
    use crate::rendering::composition::test_compositor::TestCompositor;
    use crate::rendering::composition::{SimulationTarget, SimulationVisualPatch};
    use crate::{Rect, Vector3D, Visual};

    #[test]
    fn simulation_owned_properties_survive_repaint_and_restore_current_facades() {
        let services = TestCompositor::new();
        let visual = Visual::new();
        visual.set_bounds(Rect::new(10.0, 20.0, 100.0, 50.0));
        visual.set_opacity(0.7);
        visual.set_translation(Vector3D::new(1.0, 2.0, 0.0));
        visual.set_rotation(30.0);
        visual.set_scale(Vector3::new(1.1, 1.2, 1.0));
        visual.set_center_point(Vector3::new(3.0, 4.0, 0.0));
        let comp = visual.attach_to_compositor(&services.compositor);
        visual.synchronize_composition_properties();
        let patch = SimulationVisualPatch::new()
            .with_offset(50.0, 60.0, 0.0)
            .with_translation(11.0, 12.0, 0.0)
            .with_rotation_angle(1.2)
            .with_scale(1.8, 1.9, 1.0)
            .with_center_point(7.0, 8.0, 0.0)
            .with_opacity(0.3);
        assert!(patch.apply_to_visual(&visual));

        // Hover/focus invalidation and concurrent layout/style changes must not clobber
        // an active simulation's claimed fields, but their new base values remain stored.
        visual.set_bounds(Rect::new(70.0, 80.0, 120.0, 60.0));
        visual.set_opacity(0.9);
        visual.set_translation(Vector3D::new(21.0, 22.0, 0.0));
        visual.set_rotation(60.0);
        visual.set_scale(Vector3::new(2.0, 3.0, 1.0));
        visual.set_center_point(Vector3::new(13.0, 14.0, 0.0));
        visual.synchronize_composition_properties();
        assert_eq!(comp.offset(), Vector3D::new(50.0, 60.0, 0.0));
        assert_eq!(comp.translation(), Vector3D::new(11.0, 12.0, 0.0));
        assert_eq!(comp.rotation_angle(), 1.2);
        assert_eq!(comp.scale(), Vector3D::new(1.8, 1.9, 1.0));
        assert_eq!(comp.center_point(), Vector3D::new(7.0, 8.0, 0.0));
        assert_eq!(comp.opacity(), 0.3);
        assert_eq!(comp.size(), crate::Vector::new(120.0, 60.0));

        SimulationTarget::visual(visual.clone()).reset_to_identity(false);
        assert_eq!(comp.offset(), Vector3D::new(70.0, 80.0, 0.0));
        assert_eq!(comp.translation(), Vector3D::new(21.0, 22.0, 0.0));
        assert!((comp.rotation_angle() - 60_f32.to_radians()).abs() < 1e-6);
        assert_eq!(comp.scale(), Vector3D::new(2.0, 3.0, 1.0));
        assert_eq!(comp.center_point(), Vector3D::new(13.0, 14.0, 0.0));
        assert_eq!(comp.opacity(), 0.9);
        assert_eq!(comp.simulation_property_overrides.get(), 0);
    }

    #[test]
    fn scrolling_leaves_an_offset_of_a_simulation_alone() {
        let services = TestCompositor::new();
        let visual = Visual::new();
        visual.set_bounds(Rect::new(0.0, 0.0, 100.0, 500.0));
        let comp = visual.attach_to_compositor(&services.compositor);
        visual.synchronize_composition_properties();
        let patch = SimulationVisualPatch::new().with_offset(5.0, 6.0, 0.0);
        assert!(patch.apply_to_visual(&visual));

        assert!(visual.apply_scroll_offset_fast_path(Rect::new(0.0, -40.0, 100.0, 500.0)));
        assert_eq!(comp.offset(), Vector3D::new(5.0, 6.0, 0.0));

        SimulationTarget::visual(visual.clone()).reset_to_identity(false);
        assert_eq!(comp.offset(), Vector3D::new(0.0, -40.0, 0.0));
        assert!(visual.apply_scroll_offset_fast_path(Rect::new(0.0, -80.0, 100.0, 500.0)));
        assert_eq!(comp.offset(), Vector3D::new(0.0, -80.0, 0.0));
    }

    #[test]
    fn partial_simulation_leaves_other_properties_live_and_restores_handoff_values() {
        let services = TestCompositor::new();
        let visual = Visual::new();
        visual.set_bounds(Rect::new(10.0, 20.0, 100.0, 50.0));
        let comp = visual.attach_to_compositor(&services.compositor);
        visual.synchronize_composition_properties();
        // These properties have never been claimed by a UI facade.
        comp.set_translation(Vector3D::new(3.0, 4.0, 0.0));
        comp.set_scale(Vector3D::new(2.0, 2.0, 1.0));
        SimulationVisualPatch::new()
            .with_translation_2d(40.0, 50.0)
            .apply_to_visual(&visual);
        visual.set_bounds(Rect::new(30.0, 40.0, 100.0, 50.0));
        visual.set_opacity(0.6);
        visual.synchronize_composition_properties();
        assert_eq!(comp.offset(), Vector3D::new(30.0, 40.0, 0.0));
        assert_eq!(comp.opacity(), 0.6);
        assert_eq!(comp.scale(), Vector3D::new(2.0, 2.0, 1.0));
        assert!(comp.has_simulation_override(CompositionVisual::SIMULATION_TRANSLATION));
        assert!(!comp.has_simulation_override(CompositionVisual::SIMULATION_OPACITY));

        // Claiming another field later captures its value at that time, not the start of
        // the unrelated translation simulation. Repeated updates do not overwrite it.
        comp.set_scale(Vector3D::new(4.0, 4.0, 1.0));
        SimulationVisualPatch::new()
            .with_scale_2d(1.2, 1.2)
            .apply_to_visual(&visual);
        SimulationVisualPatch::new()
            .with_scale_2d(1.5, 1.5)
            .apply_to_visual(&visual);
        SimulationTarget::visual(visual.clone()).reset_to_identity(false);
        assert_eq!(comp.translation(), Vector3D::new(3.0, 4.0, 0.0));
        assert_eq!(comp.scale(), Vector3D::new(4.0, 4.0, 1.0));
        assert_eq!(comp.opacity(), 0.6);
        assert!(!comp.simulation_property_baselines.is_some());
        // A second reset has no owned properties to clear.
        SimulationTarget::visual(visual).reset_to_identity(false);
        assert_eq!(comp.scale(), Vector3D::new(4.0, 4.0, 1.0));
    }

    #[test]
    fn pure_composition_target_keeps_existing_identity_reset_semantics() {
        let services = TestCompositor::new();
        let comp = services.compositor.create_container_visual();
        SimulationVisualPatch::new()
            .with_translation_2d(30.0, 40.0)
            .with_scale_2d(1.3, 1.4)
            .with_opacity(0.5)
            .apply_to_composition_visual(&comp);
        assert_eq!(comp.simulation_property_overrides.get(), 0);
        assert!(!comp.simulation_property_baselines.is_some());
        SimulationTarget::composition(comp.clone()).reset_to_identity(false);
        assert_eq!(comp.translation(), Vector3D::default());
        assert_eq!(comp.scale(), Vector3D::new(1.0, 1.0, 1.0));
        assert_eq!(comp.opacity(), 1.0);
    }
}
