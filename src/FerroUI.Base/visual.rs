use crate::collections::{FerroList, NotifyCollectionChangedAction, NotifyCollectionChangedEventArgs, ResetBehavior};
use crate::media::{
    affects_render_source, can_value_affect_render, BackdropEffectBoundsSource, BackdropEffectCache, CacheMode,
    DrawingContext, FlowDirection, Geometry, IBrush, IEffect, ITransform, RenderOptions, TextOptions, Transform,
};
use crate::rendering::composition::{
    owner_slot_for_visual, visual_from_owner_raw, AdornedPlace, CompositionDrawItem, CompositionDrawItemVisualExt,
    CompositionDrawListVisual, CompositionEntry, CompositionVisual, CompositionVisualCollection, Compositor,
    DrawItemList, ItemClip, KeptCompositionVisuals, NotedChanges, OpaqueOwnerSlot, ReplacedEntries, ScopedItem,
};
use crate::reactive::{Disposable, IDisposable, Subscription};
use crate::rendering::{IPresentationSource, IRenderer};
use crate::utilities::{HandlerList, OptionCell, RareCell};
use crate::{
    ferro_class, ferro_property, instantiate, AttachedProperty, DirectProperty, FerroObjectImpl,
    FerroObjectImplExt, FerroProperty, FerroPropertyChangedEventArgs, Nullable, ObjectType, PropertyChangeHandler,
    Rect, Ref, RelativePoint, StyledElement,
    StyledElementImpl, StyledElementImplExt, StyledProperty, StyledPropertyOptions, Upcast,
    VisualTreeAttachmentEventArgs, WeakRef,
};
use rustc_hash::{FxHashMap, FxHashSet};
use smallvec::SmallVec;
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Whether a visual gets a composition visual only once it shows something or something asks
/// for it (docs/porting/desktop-performance.md, section 9.41).
static COMPOSITION_VISUALS_ON_DEMAND: AtomicBool = AtomicBool::new(true);

/// A visual without a composition visual: the offset of a composition visual below it was
/// computed through its position.
const ELIDED_OFFSET_THROUGH: u8 = 1;
/// A visual without a composition visual: its position changed since then.
const ELIDED_OFFSET_MOVED: u8 = 2;
/// A visual without a composition visual: an update pass of its renderer has seen it, so its
/// bounds are those of a layout pass.
const ELIDED_SEEN: u8 = 4;
/// A visual with a composition visual: the child composition visuals and the items of that one
/// are those of the visual tree below the visual, and nothing that decides them changed since
/// they were listed (section 9.42).
const CHILDREN_LISTED: u8 = 8;
/// A visual whose `render()` pass was skipped while not effectively visible; invalidated when
/// effective visibility returns to `true`.
const ELIDED_SKIPPED_HIDDEN_RENDER: u8 = 16;
/// An elided visual whose `render()` pass was deferred while outside its `ClipToBounds` holder's
/// padded viewport; promoted back to `Dirty` once layout or scroll moves it near the viewport.
const ELIDED_DEFERRED_OFFSCREEN: u8 = 32;
/// This visual is a clip holder or ancestor on the path to at least one `ELIDED_DEFERRED_OFFSCREEN`
/// visual; changing its bounds bumps `DEFERRED_GEOMETRY_VERSION`.
const ELIDED_HAS_DEFERRED: u8 = 64;
/// A visual without a composition visual clipped to its bounds when what is below it was listed
/// (section 9.115).
const ELIDED_CLIPS: u8 = 128;
/// How many composition visuals, and how many visuals, the move of a visual without a
/// composition visual re-positions below it before the visual gets a composition visual of
/// its own instead.
pub(crate) const ELIDED_MOVE_VISUALS: u32 = 16;
const ELIDED_MOVE_NODES: u32 = 48;

/// How far a visual may stick out of the one above it and still be left out with that one. That one is more than 256 outside of the clip,
/// which is as far as 64 visuals reach that all stick out of one another.
const LEFT_OUT_OVERHANG: f64 = 4.0;
/// How many visuals may be under one that clips to its bounds and has no composition visual:
/// more of them are found, drawn and left out as one by a composition visual (section 9.115).
const CLIPPED_NODES: u32 = 32;
/// How many visual children, and how many visuals in all, may be below a visual that has no composition visual of its own (section 9.129): with
/// more it gets one. A list is then made of a small part of the window, and what changes in that part makes that list again, not the list of all
/// that is in the window. A row of a scrolled list is such a part: when it comes or goes, the list around it has one entry more or less.
/// The visuals are counted, not the entries: those that draw nothing are looked at, too, when a list is made.
pub(crate) const LISTED_CHILDREN: usize = 48;
pub(crate) const LISTED_VISUALS: usize = 48;

/// The padded rectangle outside of which nothing that a composition visual shows is seen, in the space of that visual, the visual whose
/// clip it is, and whether something is known to be left out for it, which the visuals up to that one are marked for.
pub(crate) type ClipOfHolder = Option<(Ref<Visual>, PaddedClip, bool)>;

/// The left, top, right and bottom edges of the rectangle of a [`ClipOfHolder`].
type PaddedClip = (f64, f64, f64, f64);

/// The one of a holder that nothing clips.
const NO_CLIP: PaddedClip = (f64::NEG_INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::INFINITY);

#[inline]
fn is_outside((min_x, min_y, max_x, max_y): PaddedClip, bounds: Rect) -> bool {
    bounds.x + bounds.width < min_x || bounds.x > max_x || bounds.y + bounds.height < min_y || bounds.y > max_y
}

/// Base class for controls that provides rendering and related visual
/// properties.
///
/// The visual class represents elements that have a visual on-screen
/// representation and stores all the information needed for a renderer to
/// render the control. To traverse the visual tree, use the methods in the
/// `visual_tree` module.
#[repr(C)]
pub struct Visual {
    base: StyledElement,
    bounds: Cell<Rect>,
    // Not upstream (docs/porting/desktop-performance.md, section 9.67): the two are read by
    // cloning and written whole, so they are cells without a borrow flag.
    presentation_source: OptionCell<Rc<dyn IPresentationSource>>,
    visual_parent: OptionCell<WeakRef<Visual>>,
    /// The kept value of `IsVisible`, read many times a layout pass (desktop-performance.md, 9.9).
    hot_is_visible: crate::property_store::HotValue<bool>,
    // Not upstream: what the synchronisation of the composition visual reads from the value store
    // (docs/porting/desktop-performance.md, section 9.27).
    hot_composition_inputs: crate::property_store::HotValue<CompositionStyledInputs>,
    visual_children: OnceCell<FerroList<Ref<Visual>>>,
    // Not upstream (docs/porting/desktop-performance.md, section 9.67): the events few visuals
    // have a handler for, made with the first handler.
    rare_events: RareCell<RareEvents>,
    composition_visual: OptionCell<CompositionDrawListVisual>,
    // Not upstream (docs/porting/desktop-performance.md, section 9.42): what the visual drew,
    // as an item of the composition visual of the nearest visual above it that has one, while
    // it has no composition visual of its own. The two slots are as wide as the `RefCell` the
    // first one was.
    composition_item: OptionCell<Rc<CompositionDrawItem>>,
    child_composition_visual: OptionCell<Rc<CompositionVisual>>,
    /// What the composition API of WinUI adds to the visual (the `Translation` facade, the
    /// requests to hide the composition visual, the layer composition visual): boxed and
    /// created on first use, so that a visual that uses none of it pays one pointer. Kept once
    /// made: a `OnceCell` of the box, the borrow flag inside it (section 9.107), where a
    /// `RefCell` of the option was two words.
    composition_extras: RareCell<RefCell<CompositionExtras>>,
    /// The subscription to the `changed` notification of the render
    /// transform, held while the visual is attached to a visual tree.
    // Not upstream (docs/porting/desktop-performance.md, section 9.65): the subscriptions of the
    // visual to values that tell when they change, made with the first one. Few visuals have one,
    // and the others keep a word for them.
    subscriptions: OptionCell<Box<VisualSubscriptions>>,
    // Not upstream (docs/porting/desktop-performance.md, section 9.40): the sets of its
    // renderer the visual is in, for the next update pass: the epoch of the sets and a bit for
    // each (`rendering::composition::compositing_renderer::VisualSets`).
    pub(crate) renderer_sets: Cell<u64>,
    // The small fields, together (section 9.107): between the words they took 32 bytes.
    render_options: Cell<RenderOptions>,
    text_options: Cell<TextOptions>,
    has_mirror_transform: Cell<bool>,
    // Deviation (DEVIATIONS.md, Visual tree): whether `RenderTransform` has a value, kept by its
    // change handler, so that the transforms of the visual tree skip the property read.
    has_render_transform: Cell<bool>,
    // Not upstream: whether the visual has a manipulation transform (the zoom a scroll presenter
    // applies to its content), kept so that the transforms of the visual tree skip the lookup.
    has_manipulation_transform: Cell<bool>,
    is_effectively_visible: Cell<bool>,
    has_non_uniform_z_index_children: Cell<bool>,
    // Not upstream (docs/porting/desktop-performance.md, section 9.32): the visual left its
    // visual tree and its composition visual is kept, until the next update pass of the renderer
    // or for as long as what took the visual out of the tree keeps it, in case the visual comes
    // back. While it is set the visual answers that it has no
    // composition visual, as upstream does for a visual that is not attached.
    composition_visual_departed: Cell<bool>,
    // Not upstream (section 9.32): whether the composition visual was given to something other
    // than the synchronisation of the visual tree, which may have changed it or may hold it. Such
    // a composition visual is released when the visual leaves its tree, as upstream.
    composition_visual_handed_out: Cell<bool>,
    // Not upstream (docs/porting/desktop-performance.md, section 9.41): what a visual without a
    // composition visual of its own keeps for the composition visuals below it (`ELIDED_*`),
    // and whether one with a composition visual listed what is below it (`CHILDREN_LISTED`).
    elided_state: Cell<u8>,
}

/// The state of the WinUI composition API on a visual (see
/// `docs/porting/winui-composition.md`).
/// What the synchronisation of a composition visual reads from the value store of its visual:
/// the values that are plain data, and whether each of the objects is set (an object is read
/// again at every synchronisation, since it can change without the store changing).
#[derive(Clone, Copy, Default)]
struct CompositionStyledInputs {
    opacity: f32,
    clip_to_bounds: bool,
    has_clip: bool,
    has_opacity_mask: bool,
    has_cache_mode: bool,
    has_effect: bool,
    has_backdrop_effect: bool,
    has_render_transform: bool,
}

/// The events of a visual that few visuals have a handler for (`Visual::rare_events`).
#[derive(Default)]
struct RareEvents {
    attached_to_visual_tree: HandlerList<dyn Fn(&VisualTreeAttachmentEventArgs)>,
    detached_from_visual_tree: HandlerList<dyn Fn(&VisualTreeAttachmentEventArgs)>,
    is_effectively_visible_changed: HandlerList<dyn Fn()>,
}

/// The subscriptions of a visual to values of its properties that tell when they change.
#[derive(Default)]
struct VisualSubscriptions {
    /// To the `changed` notification of the render transform, while the visual is attached.
    render_transform: Option<Subscription>,
    /// To the invalidation of the values of render-affecting properties, by property.
    affects_render: Vec<(&'static FerroProperty, RenderSubscription)>,
    /// The one handler the visual puts in the lists of the media objects of those properties: it invalidates the visual.
    invalidate: Option<Rc<dyn Fn()>>,
}

/// A subscription of a visual to the invalidation of the value of a render-affecting property.
enum RenderSubscription {
    /// The token of the visual's handler in the list of a media object
    /// ([`crate::media::invalidation_list_of_value`]).
    Listed(WeakRef<crate::FerroObject>, u64),
    /// A value that subscribes otherwise.
    Disposable(Rc<dyn IDisposable>),
}

impl RenderSubscription {
    fn end(self) {
        match self {
            Self::Listed(object, token) => {
                if let Some(object) = object.upgrade() {
                    if let Some(list) = crate::media::invalidation_list(&object) {
                        list.remove(token);
                    }
                }
            }
            Self::Disposable(subscription) => subscription.dispose(),
        }
    }
}

#[derive(Default)]
struct CompositionExtras {
    /// `UIElement.Translation`: `None` while the facade was never set, so that the translation
    /// of the composition visual is left to the application.
    translation: Option<crate::Vector3D>,
    /// The number of outstanding requests to hide the composition visual (a connected animation
    /// shows the element through a visual surface while it flies).
    hide_requests: u32,
    /// Source-free presentation suppression honored by both the compositor and immediate
    /// rendering. Unlike composition hiding, bitmap/visual-brush captures also omit it.
    render_suppression_requests: u32,
    /// The number of outstanding requests to keep the composition visual visible although the
    /// visual is not (an implicit hide animation runs).
    show_requests: u32,
    /// A composition visual shown above the children and the child composition visual: the
    /// layer of the connected animations on a top level.
    layer_visual: Option<Rc<CompositionVisual>>,
    /// Composition visuals shown after the children: the images of removed children that play
    /// their implicit hide animations (WinUI's unloading storage).
    unloading_visuals: Vec<Rc<CompositionVisual>>,
    /// The other transform facades of `UIElement` (`Rotation`, `RotationAxis`, `Scale`,
    /// `CenterPoint`, `TransformMatrix`) and the transitions (`OpacityTransition`,
    /// `RotationTransition`, `ScaleTransition`, `TranslationTransition`).
    facades: composition_facades::CompositionFacades,
    /// `UIElement.Lights`: the XAML lights the element holds (winui-materials.md), and the
    /// subscriptions that connect them while the element is in a visual tree.
    lights: Option<FerroList<Ref<crate::media::XamlLight>>>,
    lights_subscriptions: Vec<Rc<dyn IDisposable>>,
    /// The ids of the XAML lights that target the element (`XamlLight.AddTargetElement`), and
    /// the subscription that offers the element to those lights when it enters a tree.
    light_target_ids: Vec<String>,
    light_target_subscription: Option<Subscription>,
    /// The manipulation transform of the visual (see [`Visual::manipulation_transform`]).
    manipulation_transform: Option<crate::Matrix>,
    /// The theme shadow of the visual (`UIElement.Shadow`): `None` while the visual never had a
    /// `Shadow` and is not the child of a popup with one.
    theme_shadow: Option<ThemeShadowState>,
}

/// What a visual knows of the theme shadow it casts (see `visual/theme_shadow.rs`).
#[derive(Default)]
struct ThemeShadowState {
    /// The popup whose `Shadow` the visual casts as its child.
    popup: Option<WeakRef<Visual>>,
    /// Whether the visual is a popup, whose `Shadow` its child casts.
    delegates_to_child: bool,
    /// The visual that draws the shadow, shown by the parent before the composition visual of
    /// this visual.
    visual: Option<Rc<crate::rendering::composition::ThemeShadowVisual>>,
}

mod composition_facades;
mod theme_shadow;
pub(crate) use theme_shadow::theme_shadow_register_hooks;
#[cfg(test)]
mod composition_facades_tests;

pub use composition_facades::{ScalarTransition, Vector3Transition, Vector3TransitionComponents};

impl Visual {
    #[doc(hidden)]
    pub const __KIND: u16 = crate::type_kinds::VISUAL;
}

ferro_class! {
    Visual: StyledElement, virtuals VisualImpl: StyledElementImpl {
        /// Renders the visual to a drawing context.
        fn render(this, context: &mut DrawingContext);
        /// Whether a change of the size of the visual from `old` to `new`, with nothing else
        /// changed, changes what `render` draws. A visual of a class that says it does not is
        /// not recorded again for a new size alone: its size, and the clip to its bounds,
        /// reach the compositor as properties; whatever else changes its drawing invalidates
        /// it as before (a FerroUI addition, docs/porting/desktop-performance.md, sections
        /// 9.87 and 9.89).
        ///
        /// The member describes `render` and is inherited only with it: `Visual` draws
        /// nothing, and a new size changes nothing; a class that overrides `render` and not
        /// this member, and any class written as a plain `impl`, is drawn again when it is
        /// resized, as every visual was.
        fn resize_changes_drawing(this, old: crate::Size, new: crate::Size) -> bool,
            follows render else Visual::resize_redraws;
        /// Called when the control is added to a rooted visual tree.
        fn on_attached_to_visual_tree(this, e: &VisualTreeAttachmentEventArgs);
        /// Called when the control is removed from a rooted visual tree.
        fn on_detached_from_visual_tree(this, e: &VisualTreeAttachmentEventArgs);
        cold {
            /// Calls the `on_attached_to_visual_tree` method for this control and
            /// all of its visual descendants.
            fn on_attached_to_visual_tree_core(this, e: &VisualTreeAttachmentEventArgs);
            /// Calls the `on_detached_from_visual_tree` method for this control
            /// and all of its visual descendants.
            fn on_detached_from_visual_tree_core(this, e: &VisualTreeAttachmentEventArgs);
            /// Called when the control's visual parent changes.
            fn on_visual_parent_changed(this, old_parent: Option<&Ref<Visual>>, new_parent: Option<&Ref<Visual>>);
            /// Whether the control ignores the flow direction policies, i.e. is
            /// never mirrored.
            fn bypass_flow_direction_policies(this) -> bool;
            /// Computes the `has_mirror_transform` value according to the flow
            /// direction of this visual and its parent.
            fn invalidate_mirror_transform(this);
            /// The corner radius the visual clips its content with when
            /// `clip_to_bounds` is set; `None` for a plain rectangular clip.
            /// (Upstream: the `IVisualWithRoundRectClip` interface.)
            fn clip_to_bounds_radius(this) -> Option<crate::CornerRadius>;
            /// Whether the visual provides a custom hit test (upstream: `visual is ICustomHitTest`).
            ///
            /// Checked during composition updates when deciding whether a visual needs its own
            /// composition visual and whether subtree-bounds hit-test culling must be disabled,
            /// so implementations whose [`custom_hit_test`](Self::custom_hit_test) runs re-entrant
            /// hit tests (such as `LightDismissOverlayLayer`) can override this without executing
            /// `custom_hit_test(Point::default())` during the render pass.
            fn has_custom_hit_test(this) -> bool;
            /// The custom hit test of the visual at a point in its own
            /// coordinates; `None` when the visual has none and is hit by what
            /// it occupies or draws. (Upstream: the `ICustomHitTest` interface;
            /// a class implementing it overrides this and the geometry form.)
            fn custom_hit_test(this, point: crate::Point) -> Option<bool>;
            /// The custom hit test of the visual against a geometry in its own
            /// coordinates; `None` when the visual has none.
            fn custom_hit_test_geometry(this, geometry: &Ref<crate::media::Geometry>) -> Option<crate::media::IntersectionResult>;
            /// Ensures that the visual is ready to use as the visual in a
            /// visual brush. (Upstream: the `IVisualBrushInitialize` interface;
            /// a class implementing it overrides this.)
            fn ensure_initialized_for_visual_brush(this);
            /// Creates the composition visual of the visual on `compositor`.
            fn create_composition_visual(this, compositor: &Rc<Compositor>) -> CompositionDrawListVisual;
            /// Releases the composition visual of the visual.
            fn detach_from_compositor(this);
            /// Makes the children of the composition visual match the visual
            /// children (in Z order) and the child composition visual.
            fn synchronize_composition_child_visuals(this);
            /// Copies the properties of the visual to its composition visual.
            fn synchronize_composition_properties(this);
            /// Whether the visual has a composition visual of its own whatever it draws: a class
            /// whose [`create_composition_visual`](Self::create_composition_visual) makes a
            /// composition visual that shows something itself says so here. Any other visual gets
            /// its composition visual once it sets something the compositor applies, or is asked
            /// for it (docs/porting/desktop-performance.md, section 9.41); until then what it draws
            /// is an item of the composition visual of the nearest visual above it that has one
            /// (section 9.42).
            fn requires_composition_visual(this) -> bool;
        }
    }
}

/// The places of the visuals (the lower halves of the numbers) in the order of their Z index, those of one Z index as they are given. Each is asked for its
/// Z index once.
pub(crate) fn places_by_z_index(visuals: &[Ref<Visual>]) -> Vec<u64> {
    let key = |(place, visual): (usize, &Ref<Visual>)| (u64::from(visual.z_index() as u32 ^ (1 << 31)) << 32) | place as u64;
    let mut keys: Vec<u64> = visuals.iter().enumerate().map(key).collect();
    keys.sort_unstable();
    keys
}

crate::ferro_thread_local! {
    static ROOTED_VISUAL_CHILDREN_COUNT: Cell<i32> = const { Cell::new(0) };
}
crate::ferro_class_info!(Visual { new: Visual::new });

#[cfg(test)]
crate::ferro_thread_local! {
    /// How many visuals were looked at to list what a composition visual shows.
    pub(crate) static LISTED_FOR_TESTS: Cell<usize> = const { Cell::new(0) };
    /// How many children were looked at to find where the noted ones are.
    pub(crate) static SEARCHED_FOR_TESTS: Cell<usize> = const { Cell::new(0) };
}

crate::ferro_thread_local! {
    // Not upstream: a version of what the effective viewports of the visuals are computed from (the
    // bounds, the visual parents, `ClipToBounds`, `RenderTransform` and `RenderTransformOrigin` of
    // the visuals of the thread), which the layout manager reads to reuse the viewports of shared
    // ancestors within one pass (DEVIATIONS.md, Layout).
    //
    // The second one is a version of which visuals of the thread have a composition visual and which
    // are in a tree. With the version of the geometry it says whether where the visuals without a
    // composition visual are shown changed (`CompositionItemPlacements`), which every question for such a place compares.
    static PLACE_VERSIONS: (Cell<u64>, Cell<u64>) = const { (Cell::new(0), Cell::new(0)) };
    // Bumped only when a deferred-offscreen visual or an ancestor on its path to its clip holder
    // changes bounds, so unrelated animations/hovers/toggles skip offscreen re-checks.
    static DEFERRED_GEOMETRY_VERSION: Cell<u64> = const { Cell::new(0) };
}

/// The version of the geometry of the visuals of the thread (see `PLACE_VERSIONS`).
#[inline]
pub(crate) fn geometry_version() -> u64 {
    ferroui_windowing_contracts::input::text_input::visual_geometry_version()
}

/// The version of geometry affecting deferred-offscreen visuals.
#[inline]
pub(crate) fn deferred_geometry_version() -> u64 {
    DEFERRED_GEOMETRY_VERSION.with(Cell::get)
}

#[inline]
fn bump_deferred_geometry_version() {
    DEFERRED_GEOMETRY_VERSION.with(|version| version.set(version.get().wrapping_add(1)));
}

/// Elements were shown or hidden, or left the tree: the layout goes to the root from the next element it comes to.
fn ways_changed(source: &dyn IPresentationSource) {
    if let Some((manager, _)) = source.layout_and_renderer() {
        manager.ways_changed();
    }
}

#[inline]
fn bump_geometry_version() {
    ferroui_windowing_contracts::input::text_input::bump_visual_geometry_version();
    PLACE_VERSIONS.with(|(geometry, _)| geometry.set(geometry.get().wrapping_add(1)));
}

#[inline]
fn bump_composition_holder_version() {
    PLACE_VERSIONS.with(|(_, holders)| holders.set(holders.get().wrapping_add(1)));
}

/// Where what a visual without a composition visual drew is shown, or what is below one is.
#[derive(Clone)]
pub(crate) struct CompositionItemPlacement {
    /// The nearest visual above that has a composition visual.
    pub(crate) holder: Ref<Visual>,
    /// The place in the holder.
    pub(crate) position: (f64, f64),
    /// The place an item has: in the nearest visual around it whose own item cuts it, or in the holder (section 9.130).
    pub(crate) offset: (f64, f64),
}

/// Where the visuals without a composition visual are shown, for the visuals an update pass of a
/// renderer records one after another (docs/porting/desktop-performance.md, section 9.47): the
/// visual that shows what is below a visual without a composition visual, and where that visual
/// is in it, by the address of the visual. The visuals of a subtree share the visuals above them,
/// so the walk up to the composition visual is made once for them. The entries are valid while
/// the geometry of the visuals, their composition visuals and their trees do not change, which
/// the two versions say; the renderer empties the map at the end of its pass. The last place alone is
/// known in the next pass as well, without a visual held for it: what is drawn again in every frame of
/// a window where nothing moves asks for the same one each time (section 9.193).
#[derive(Default)]
pub(crate) struct CompositionItemPlacements {
    versions: (u64, u64),
    below: FxHashMap<usize, CompositionItemPlacement>,
    /// The parent that was asked for last, and where what is below it is. A visual that is recorded asks up to three times
    /// (whether it is far outside, where its item is, what moves with it), and the next one is mostly below the same
    /// parent: all of that is one search of the map (section 9.135).
    last: Option<(WeakRef<Visual>, CompositionItemPlacement)>,
    /// What the first walk found, until there is a second one: where the visuals of a pass have one parent, it is the only one, and nothing is searched for.
    first: Vec<(usize, CompositionItemPlacement)>,
    /// `last`, when the pass before ended: the parent, the holder, and the place and the offset in it.
    rested: Option<(WeakRef<Visual>, WeakRef<Visual>, (f64, f64), (f64, f64))>,
    /// `last` is the one of the pass before.
    is_of_before: bool,
    /// A holder and the padded rectangle of its clip (`clip_of_holder`), of which only one use is made: what reaches into it is recorded, which
    /// is right wherever the clip is by now.
    seen: Option<(WeakRef<Visual>, PaddedClip)>,
    /// How often the map was searched for a parent.
    #[cfg(test)]
    pub(crate) searches: usize,
}

impl CompositionItemPlacements {
    /// Drops the entries the changes since they were computed made stale.
    fn validate(&mut self) {
        let versions = PLACE_VERSIONS.with(|(geometry, holders)| (geometry.get(), holders.get()));
        if self.versions != versions {
            self.clear();
            self.versions = versions;
        } else if let Some((parent, holder, position, offset)) = self.rested.take() {
            if let Some(holder) = holder.upgrade() {
                self.last = Some((parent, CompositionItemPlacement { holder, position, offset }));
                self.is_of_before = true;
            }
        }
    }

    /// The pass of the renderer ends: the entries hold visuals, and are released.
    pub(crate) fn rest(&mut self) {
        if let Some((parent, CompositionItemPlacement { holder, position, offset })) = self.last.take() {
            self.rested = Some((parent, holder.downgrade(), position, offset));
        }
        self.first.clear();
        self.below.clear();
    }

    /// Whether what is at `bounds` in `holder` is known to be near enough to its clip to be seen soon.
    fn is_seen(&self, holder: &Ref<Visual>, bounds: Rect) -> bool {
        self.seen.as_ref().is_some_and(|(of, clip)| of.points_to(holder) && !is_outside(*clip, bounds))
    }

    /// Where what is below `parent` is, if it is the parent that was asked for last.
    #[inline]
    fn last_below(&self, parent: &WeakRef<Visual>) -> Option<&CompositionItemPlacement> {
        self.last.as_ref().filter(|(last, _)| last.ptr_eq(parent)).map(|(_, below)| below)
    }

    /// Keeps where the visuals below the visual `key` are shown. The visuals of a pass come in the order of the tree, so the ones above
    /// the next one are among the last that were kept: a full map is emptied, and what is needed of it is found again with one walk
    /// (section 9.129). Without an end the map has an entry for every visual of a window that has children, and emptying it writes to all the
    /// room it has, in each frame after that one too.
    fn keep(&mut self, key: usize, placement: CompositionItemPlacement) {
        if self.last.is_none() {
            self.first.push((key, placement));
            return;
        }
        if self.below.len() == Self::KEPT {
            self.below.clear();
        }
        self.below.insert(key, placement);
    }

    /// Another walk begins: what the first one found can be searched from now on.
    fn walk(&mut self) {
        if std::mem::take(&mut self.is_of_before) {
            self.last = None;
        }
        if self.last.is_some() && !self.first.is_empty() {
            let mut first = std::mem::take(&mut self.first);
            first.drain(..).for_each(|(key, placement)| self.keep(key, placement));
            self.first = first;
        }
    }

    /// The most entries that are kept.
    pub(crate) const KEPT: usize = 512;

    /// Releases the visuals the entries hold.
    pub(crate) fn clear(&mut self) {
        self.last = None;
        self.rested = None;
        self.is_of_before = false;
        self.seen = None;
        self.first.clear();
        self.below.clear();
    }

    /// The number of visuals a placement is kept for.
    #[cfg(test)]
    pub(crate) fn count(&self) -> usize {
        self.first.len() + self.below.len()
    }
}

crate::ferro_overrides! { impl FerroObjectImpl for Visual {
    // The handler leaves where the property is not one it named (`reacts_to`); the theme
    // variant only concerns a visual that may cast the shadow of the theme.
    inherited_reactions: crate::InheritedReactions::to(|property| {
        if property == crate::styling::ThemeVariant::actual_theme_variant_property().as_property() {
            crate::InheritedReaction::While(|object, _| {
                // SAFETY: the question of the class is only asked for its objects
                // (`InheritedReaction::While`), which have a `Visual` at offset zero.
                unsafe { crate::cast_this::<crate::FerroObject, Visual>(object) }.may_cast_theme_shadow()
            })
        } else {
            property.has_change_handler(PropertyChangeHandler::Visual).into()
        }
    })
    .for_every_property();

    fn constructed(this: &Self) {
        Self::parent_constructed(this);

        // Disable transitions until we're added to the visual tree.
        this.start_without_transitions();
    }

    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);

        if change.reaches(PropertyChangeHandler::Visual) {
            this.visual_property_changed(change);
        }
    }
} }

crate::ferro_overrides! { impl StyledElementImpl for Visual {
    fn on_templated_parent_control_theme_changed(this: &Self) {
        Self::parent_on_templated_parent_control_theme_changed(this);
        let templated_parent = this.templated_parent();
        if let Some(children) = this.visual_children.get() {
            for child in children.snapshot().iter() {
                if child.templated_parent() == templated_parent {
                    child.on_templated_parent_control_theme_changed();
                }
            }
        }
    }
} }

#[crate::ferro_override]
impl VisualImpl for Visual {
    fn render(_this: &Self, _context: &mut DrawingContext) {}

    fn on_attached_to_visual_tree_core(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        this.presentation_source.set(Some(e.presentation_source().clone()));
        bump_composition_holder_version();
        ROOTED_VISUAL_CHILDREN_COUNT.with(|count| count.set(count.get() + 1));

        if this.has_render_transform.get() {
            if let Some(render_transform) = this.render_transform() {
                if let Some(mutable_transform) = render_transform.as_mutable_transform() {
                    let weak = this.to_ref().downgrade();
                    let subscription = mutable_transform.changed(Rc::new(move || {
                        if let Some(visual) = weak.upgrade() {
                            visual.render_transform_value_changed();
                        }
                    }));
                    this.set_render_transform_subscription(Some(Subscription::new(subscription)));
                }
            }
        }

        this.enable_transitions();
        let renderer = e.presentation_source().renderer();
        if let Some(compositor) = renderer.compositor() {
            // Not upstream (section 9.41): the root, a visual that returns with the composition
            // visual it had and one that holds a composition visual are attached here. Any other
            // visual gets its composition visual from the update pass of the renderer, once it
            // is known to show something, or when something asks for it.
            if !Self::composition_visuals_on_demand()
                || !this.visual_parent.is_some()
                || this.composition_visual_departed.get()
                || this.composition_visual.is_some()
            {
                this.attach_to_compositor_core(&compositor, Some(&*renderer));
            } else if let Some(item) = this.composition_item.get() {
                // It is back with what it drew (section 9.42).
                if item.is_departed() {
                    crate::perf_count!(DrawingItemsKept);
                    item.set_departed(false);
                }
            }
        }

        this.invalidate_mirror_transform();
        let parent = this.visual_parent();
        this.update_is_effectively_visible(parent.as_ref().is_none_or(|p| p.is_effectively_visible()));
        this.on_attached_to_visual_tree(e);
        if let Some(events) = this.rare_events.get().filter(|events| !events.attached_to_visual_tree.is_empty()) {
            for (_, handler) in events.attached_to_visual_tree.snapshot().iter() {
                handler(e);
            }
        }
        this.invalidate_visual();

        if let Some(parent) = &parent {
            // Only the root of an attached subtree needs to tell its already-attached parent
            // to recalculate composition children; descendants inside the new subtree are
            // collected when that parent synchronizes.
            if e.attachment_point().is_some_and(|ep| ep.ptr_eq(parent)) {
                renderer.children_reordered(parent);
            }
            // `holders` counts the stores of inheriting properties only: ZIndex does not
            // inherit, so the value itself says whether the parent sorts its children. A Z
            // index set before the visual joined its parent is only seen here.
            if this.z_index() != 0 {
                parent.has_non_uniform_z_index_children.set(true);
            }
        }

        if let Some(children) = this.visual_children.get() {
            let this_ref = this.to_ref();
            for child in children.snapshot().iter() {
                // An event handler may have modified the children: skip a
                // child which has already been attached, or which has been
                // removed from this visual (this is a snapshot).
                let attached_here = child
                    .presentation_source()
                    .is_some_and(|s| Rc::ptr_eq(&s, e.presentation_source()));
                if !attached_here && child.visual_parent().is_some_and(|p| p == this_ref) {
                    child.on_attached_to_visual_tree_core(e);
                }
            }
        }
    }

    fn on_detached_from_visual_tree_core(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        ROOTED_VISUAL_CHILDREN_COUNT.with(|count| count.set(count.get() - 1));

        this.set_render_transform_subscription(None);

        this.disable_transitions();
        this.update_is_effectively_visible(true);
        this.on_detached_from_visual_tree(e);
        this.detach_from_compositor();
        if let Some(events) = this.rare_events.get().filter(|events| !events.detached_from_visual_tree.is_empty()) {
            for (_, handler) in events.detached_from_visual_tree.snapshot().iter() {
                handler(e);
            }
        }
        // The renderer is told once the visual is out of the tree: that is how it knows a visual
        // that left from one that has no composition visual (section 9.41).
        let source = this.presentation_source.take();
        bump_composition_holder_version();
        if this.is_deferred_offscreen() {
            // Wake `CompositingRenderer::promote_deferred_offscreen` on the next update pass so
            // dead `WeakRef<Visual>` entries are pruned promptly instead of pinning RcBox slabs
            // across page switches.
            bump_deferred_geometry_version();
        }
        if let Some(source) = source {
            source.renderer().add_dirty(this);
        }
        this.elided_state.set(0);

        if let Some(children) = this.visual_children.get() {
            for child in children.snapshot().iter() {
                // A child removed within an event handler has already been
                // detached by the removal itself.
                if child.presentation_source().is_some() {
                    child.on_detached_from_visual_tree_core(e);
                }
            }
        }
    }

    fn on_attached_to_visual_tree(_this: &Self, _e: &VisualTreeAttachmentEventArgs) {}

    fn on_detached_from_visual_tree(_this: &Self, _e: &VisualTreeAttachmentEventArgs) {}

    fn on_visual_parent_changed(this: &Self, old_parent: Option<&Ref<Visual>>, new_parent: Option<&Ref<Visual>>) {
        this.raise_direct_property_changed(
            Self::visual_parent_property(),
            &old_parent.cloned(),
            &new_parent.cloned(),
        );
    }

    fn bypass_flow_direction_policies(_this: &Self) -> bool {
        false
    }

    fn clip_to_bounds_radius(_this: &Self) -> Option<crate::CornerRadius> {
        None
    }

    fn has_custom_hit_test(this: &Self) -> bool {
        this.custom_hit_test(crate::Point::default()).is_some()
    }

    fn custom_hit_test(_this: &Self, _point: crate::Point) -> Option<bool> {
        None
    }

    fn custom_hit_test_geometry(
        _this: &Self,
        _geometry: &Ref<crate::media::Geometry>,
    ) -> Option<crate::media::IntersectionResult> {
        None
    }

    fn ensure_initialized_for_visual_brush(_this: &Self) {}

    fn create_composition_visual(this: &Self, compositor: &Rc<Compositor>) -> CompositionDrawListVisual {
        CompositionDrawListVisual::new(compositor, this)
    }

    fn requires_composition_visual(_this: &Self) -> bool {
        false
    }

    fn resize_changes_drawing(_this: &Self, _old: crate::Size, _new: crate::Size) -> bool {
        // `render` of this class draws nothing.
        false
    }

    fn detach_from_compositor(this: &Self) {
        // What showed the composition visual of the visual has a child less, and its shadow.
        if let Some(shown) = this.composition_visual.get() {
            if let Some(shadow) = this.theme_shadow_visual() {
                Self::note_child_visual_left(shadow.visual());
            }
            Self::note_child_visual_left(&shown);
            if shown.follows() {
                this.follow(None);
            }
        }
        // The shadow visual belongs to the composition visual it follows.
        this.release_theme_shadow_visual();
        this.detach_composition_item();
        if this.composition_visual_departed.get() || this.keep_departed_composition_visual() {
            return;
        }
        let composition_visual = this.composition_visual.take();
        if let Some(composition_visual) = composition_visual {
            bump_composition_holder_version();
            this.release_composition_visual(&composition_visual);
        }
        // Nothing holds a composition visual of this visual any more: in its next tree the
        // visual gets one when it needs one (section 9.41).
        this.composition_visual_handed_out.set(false);
    }

    fn synchronize_composition_child_visuals(this: &Self) {
        let Some(composition_visual) = this.own_composition_visual() else { return };
        // Listed from here on (section 9.42): what changes the tree below while the lists are
        // made (a composition visual one of them asks for) says so again.
        this.elided_state.set(this.elided_state.get() | CHILDREN_LISTED);
        let composition_children = composition_visual.children();
        // Not upstream: a visual with nothing under it (no visual children, no child composition
        // visual, no layer and no unloading visuals) is expected to have no composition children;
        // that is the case of most visuals a frame draws, and it is answered without the lists
        // below (docs/porting/desktop-performance.md, section 9.28).
        if this.visual_children.get().is_none_or(FerroList::is_empty)
            && !this.child_composition_visual.is_some()
            && this.composition_extras.get().is_none()
        {
            if composition_children.count() != 0 {
                composition_children.clear();
            }
            composition_visual.clear_draw_items();
            return;
        }
        crate::perf_count!(CompositionChildrenListed);
        let mut visual_children: Rc<Vec<Ref<Visual>>> =
            this.visual_children_snapshot().unwrap_or_else(|| Rc::new(Vec::new()));

        // Not upstream (section 9.41): a child without a composition visual stands for the
        // composition visuals nearest below it, in its own order. The list is then the one the
        // composition children are, already in Z order.
        //
        // What the visuals between drew is shown by this composition visual, as its items
        // (section 9.42): `items` in paint order, and for each composition child the number of
        // them painted before it.
        let flattened = visual_children.iter().any(|child| !child.has_composition_visual());
        let mut items: Vec<Rc<CompositionDrawItem>> = Vec::new();
        let mut items_before: Vec<u32> = Vec::new();
        if flattened {
            let holds_items = composition_visual.holds_drawing_items();
            let mut entries = Vec::with_capacity(visual_children.len());
            // The visuals whose clip an item cannot be, since a composition visual is under them,
            // and those that have much under them (sections 9.115 and 9.129).
            let mut needed = Vec::new();
            this.list_composition_entries(&mut entries, &mut needed);
            // Those are listed already as what they become.
            let mut again = false;
            if !holds_items {
                // This composition visual shows no drawing but its own (it became the nearest
                // one above them since they drew): they get composition visuals.
                needed.extend(entries.iter().filter_map(|entry| match entry {
                    CompositionEntry::Item(visual, _) => Some(visual.clone()),
                    CompositionEntry::Visual(_) => None,
                }));
                again = !needed.is_empty();
            }
            for visual in needed.drain(..) {
                again |= visual.materialize_composition_visual().is_none();
            }
            if again {
                entries.clear();
                this.list_composition_entries(&mut entries, &mut needed);
            }
            let mut nearest = Vec::with_capacity(entries.len());
            for entry in entries {
                match entry {
                    CompositionEntry::Visual(visual) => {
                        items_before.push(items.len() as u32);
                        nearest.push(visual);
                    }
                    CompositionEntry::Item(_, item) => {
                        if holds_items {
                            items.push(item);
                        }
                    }
                }
            }
            visual_children = Rc::new(nearest);
        }
        #[cfg(test)]
        if !flattened {
            LISTED_FOR_TESTS.set(LISTED_FOR_TESTS.get() + visual_children.len());
        }

        let is_sorted = !flattened && this.has_non_uniform_z_index_children() && visual_children.len() > 1;
        let sorted_children = is_sorted.then(|| places_by_z_index(&visual_children));

        let others = this.other_composition_children(&composition_visual);

        let child_count = visual_children.len();
        let child_at = |c: usize| -> &Ref<Visual> {
            match &sorted_children {
                Some(sorted) => &visual_children[sorted[c] as u32 as usize],
                None => &visual_children[c],
            }
        };

        // The visuals that draw the theme shadows of the children, each shown just before the
        // visual of its child (WinUI parents it under the prepend visual of the caster), so that
        // it is under the child and clipped by the clips of this visual, not by the child's.
        // Looked at only when a child may cast one.
        let shadows: Option<Vec<Option<Rc<CompositionVisual>>>> =
            if visual_children.iter().any(|child| child.may_cast_theme_shadow()) {
                Some((0..child_count).map(|c| child_at(c).ensure_theme_shadow_composition_visual()).collect())
            } else {
                None
            };
        let shadow_at = |c: usize| -> Option<&Rc<CompositionVisual>> {
            shadows.as_ref().and_then(|shadows| shadows[c].as_ref())
        };

        // Where the composition children are among the items: a shadow is where its caster is,
        // and a child without an entry is after every item.
        let mut positions: Vec<u32> = Vec::new();
        if !items.is_empty() {
            for (c, before) in items_before.iter().enumerate() {
                if shadow_at(c).is_some() {
                    positions.push(*before);
                }
                positions.push(*before);
            }
            while positions.last().is_some_and(|position| *position as usize == items.len()) {
                positions.pop();
            }
        }
        composition_visual.set_draw_items(items, positions);

        // A shadow is shown by the visual that shows its caster, and a composition visual that was shown by a visual further up (this visual had no
        // composition visual then, section 9.41) leaves it.
        let own = (0..child_count).flat_map(|c| {
            let child = child_at(c).own_composition_visual().map(|child| (*child).clone());
            shadow_at(c).cloned().into_iter().chain(child)
        });
        let count = others.len();
        composition_children.set_all(own.chain(others), count);
    }

    fn synchronize_composition_properties(this: &Self) {
        let Some(comp) = this.own_composition_visual() else { return };
        // What was given the composition visual, or set something of the composition API on the
        // visual, sees the offset and the parent of the composition visual: they are those of
        // the visual tree, since the parent then has a composition visual too (section 9.41).
        if this.is_composition_observable() {
            this.ensure_parent_composition_visual();
        }
        let bounds = this.bounds();

        // The implicit animations of the transitions, installed before the properties are
        // written (so that a change animates), except on the first synchronization of a new
        // composition visual (so that the initial values do not).
        this.apply_composition_transitions(&comp, false);

        // Composition property assignment replaces an animation, including assignment of
        // an unchanged API-side value. Only forward actual framework changes to the handoff
        // visual, so an unrelated repaint does not replace an application's animation.
        let offset = this.composition_offset(true);
        if !comp.has_simulation_override(CompositionVisual::SIMULATION_OFFSET) && comp.offset() != offset {
            comp.set_offset(offset);
        }
        let size = crate::Vector::new(bounds.width, bounds.height);
        if comp.size() != size { comp.set_size(size); }
        let visible = (this.is_drawn() || this.is_shown_by_composition())
            && !this.is_hidden_by_composition() && !this.is_render_suppressed();
        if comp.visible() != visible { comp.set_visible(visible); }
        // The styled values the composition visual follows, read from the value store once per
        // change of the store: an object that is absent then is not looked up again, and one
        // that is present is read as before, since it can change without the store changing.
        let inputs = this.composition_styled_inputs();
        let opacity = inputs.opacity;
        if !comp.has_simulation_override(CompositionVisual::SIMULATION_OPACITY) && comp.opacity() != opacity {
            comp.set_opacity(opacity);
        }
        if comp.clip_to_bounds() != inputs.clip_to_bounds { comp.set_clip_to_bounds(inputs.clip_to_bounds); }
        comp.set_clip(if inputs.has_clip { this.clip().and_then(|clip| clip.platform_impl()) } else { None });

        let opacity_mask = if inputs.has_opacity_mask { this.opacity_mask() } else { None };
        let same_mask = match (comp.opacity_mask(), &opacity_mask) {
            (Some(a), Some(b)) => *a == **b,
            (None, None) => true,
            _ => false,
        };
        if !same_mask {
            comp.set_opacity_mask(opacity_mask);
        }

        let cache_mode = if inputs.has_cache_mode {
            this.cache_mode().map(|cache_mode| cache_mode.get_for_compositor(comp.compositor()))
        } else {
            None
        };
        let same_cache_mode = match (comp.cache_mode(), &cache_mode) {
            (Some(a), Some(b)) => Rc::ptr_eq(&a, b),
            (None, None) => true,
            _ => false,
        };
        if !same_cache_mode {
            comp.set_cache_mode(cache_mode);
        }

        if !comp.has_simulation_effect_override() {
            let effect = if inputs.has_effect { this.effect() } else { None };
            comp.restore_unowned_simulation_effect(effect);
        }

        // The backdrop effect and how it is drawn. The two modes are read only for a visual
        // that has one, and reach a composition visual that had one.
        let backdrop_effect = if inputs.has_backdrop_effect { this.backdrop_effect() } else { None };
        if !crate::media::EffectExtensions::effect_equals(comp.backdrop_effect().as_deref(), backdrop_effect.as_deref())
        {
            comp.set_backdrop_effect(backdrop_effect.as_ref().map(crate::media::EffectExtensions::to_immutable));
        }
        let (bounds_source, backdrop_cache) = if inputs.has_backdrop_effect {
            (this.backdrop_effect_bounds_source(), this.backdrop_effect_cache())
        } else {
            Default::default()
        };
        if comp.backdrop_effect_bounds_source() != bounds_source {
            comp.set_backdrop_effect_bounds_source(bounds_source);
        }
        if comp.backdrop_effect_cache() != backdrop_cache {
            comp.set_backdrop_effect_cache(backdrop_cache);
        }

        comp.set_render_options(this.render_options());
        comp.set_text_options(this.text_options());

        let mut render_transform = crate::Matrix::IDENTITY;

        if this.has_mirror_transform() {
            render_transform = crate::Matrix::new(-1.0, 0.0, 0.0, 1.0, bounds.width, 0.0);
        }

        if let Some(transform) = if inputs.has_render_transform { this.render_transform() } else { None } {
            let origin = this.render_transform_origin().to_pixels(crate::Size::new(bounds.width, bounds.height));
            let offset = crate::Matrix::create_translation(origin.x, origin.y);
            render_transform = render_transform * ((-offset) * transform.value() * offset);
        }

        // The `TransformMatrix` facade follows the render transform (see
        // `composition_facade_transform_matrix`).
        if let Some(facade) = this.composition_facade_transform_matrix() {
            render_transform = render_transform * facade;
        }

        // The zoom of a scroll presenter, after the transforms of the element itself.
        if let Some(manipulation) = this.manipulation_transform() {
            render_transform = render_transform * manipulation;
        }

        if comp.transform_matrix() != render_transform { comp.set_transform_matrix(render_transform); }

        if !comp.has_simulation_override(CompositionVisual::SIMULATION_TRANSLATION) {
            if let Some(translation) = this.composition_translation() {
                if comp.translation() != translation { comp.set_translation(translation); }
            }
        }

        this.synchronize_composition_facades(&comp);
        this.apply_composition_transitions(&comp, true);

        // The shadow of the theme follows the size, the visibility, the elevation and the theme.
        this.update_theme_shadow_visual();
    }

    fn invalidate_mirror_transform(this: &Self) {
        if Self::flow_direction_property().as_property().holders() == 0 {
            if this.has_mirror_transform() {
                this.set_has_mirror_transform(false);
            }
            return;
        }
        let flow_direction = this.flow_direction();
        let mut parent_flow_direction = FlowDirection::LeftToRight;
        let bypass = this.bypass_flow_direction_policies();
        let mut parent_bypass = false;

        if let Some(parent) = this.visual_parent() {
            parent_flow_direction = parent.flow_direction();
            parent_bypass = parent.bypass_flow_direction_policies();
        }

        let this_should_be_mirrored = flow_direction == FlowDirection::RightToLeft && !bypass;
        let parent_should_be_mirrored = parent_flow_direction == FlowDirection::RightToLeft && !parent_bypass;

        this.set_has_mirror_transform(this_should_be_mirrored != parent_should_be_mirrored);
    }
}

// Deviation (DEVIATIONS.md, Visual tree): the subscriptions to the values of
// the render-affecting properties are weak events in the managed original (`InvalidatedWeakEvent`): the value does not
// keep the visual, and the entries of visuals that were collected are removed
// from its list when the list is compacted. Here the handler of a visual holds
// it weakly too, and the visual takes its handlers out of the lists when it is
// dropped: a value many visuals share (the geometry of an icon that is a
// resource) would otherwise keep one entry, and the memory of the visual its
// weak reference holds, for every visual that ever drew it.
impl Drop for Visual {
    fn drop(&mut self) {
        if let Some(mut subscriptions) = self.subscriptions.take() {
            for (_, subscription) in subscriptions.affects_render.drain(..) {
                subscription.end();
            }
        }
    }
}

crate::ferro_properties! { impl Visual {
    ferro_property!(
        /// Defines the `Bounds` property.
        pub fn bounds_property() -> DirectProperty<Visual, Rect> {
            FerroProperty::register_direct::<Visual, _>("Bounds", |o| o.bounds(), None, Rect::default())
        }
    );

    ferro_property!(
        /// Defines the `ClipToBounds` property.
        pub fn clip_to_bounds_property() -> StyledProperty<bool> {
            FerroProperty::register::<Visual, _>("ClipToBounds", false)
        }
    );

    ferro_property!(
        /// Defines the `Clip` property.
        pub fn clip_property() -> StyledProperty<Option<Ref<Geometry>>> {
            FerroProperty::register::<Visual, _>("Clip", None)
        }
    );

    ferro_property!(
        /// Defines the `Shadow` property (WinUI `UIElement.Shadow`): the shadow the element casts,
        /// a [`ThemeShadow`](crate::media::ThemeShadow).
        pub fn shadow_property() -> StyledProperty<Option<Ref<crate::media::Shadow>>> {
            FerroProperty::register::<Visual, _>("Shadow", None)
        }
    );

    ferro_property!(
        /// Defines the `Translation` property (WinUI `UIElement.Translation`): the facade
        /// [`translation`](Visual::translation) as a property markup can set
        /// (`Translation="0,0,32"`).
        pub fn translation_property() -> DirectProperty<Visual, crate::Vector3D> {
            FerroProperty::register_direct::<Visual, _>(
                "Translation",
                |o| o.translation(),
                Some(|o, value| o.set_translation(value)),
                crate::Vector3D::default(),
            )
        }
    );

    ferro_property!(
        /// Defines the `CacheMode` property.
        pub fn cache_mode_property() -> StyledProperty<Option<Ref<CacheMode>>> {
            FerroProperty::register::<Visual, _>("CacheMode", None)
        }
    );

    ferro_property!(
        /// Defines the `Effect` property.
        pub fn effect_property() -> StyledProperty<Option<Rc<dyn IEffect>>> {
            FerroProperty::register::<Visual, _>("Effect", None)
        }
    );

    ferro_property!(
        /// Defines the `BackdropEffect` property: the effect applied to what is drawn behind
        /// the visual.
        pub fn backdrop_effect_property() -> StyledProperty<Option<Rc<dyn IEffect>>> {
            FerroProperty::register::<Visual, _>("BackdropEffect", None)
        }
    );

    ferro_property!(
        /// Defines the `BackdropEffectBoundsSource` property.
        pub fn backdrop_effect_bounds_source_property() -> StyledProperty<BackdropEffectBoundsSource> {
            FerroProperty::register::<Visual, _>("BackdropEffectBoundsSource", BackdropEffectBoundsSource::Layout)
        }
    );

    ferro_property!(
        /// Defines the `BackdropEffectCache` property.
        pub fn backdrop_effect_cache_property() -> StyledProperty<BackdropEffectCache> {
            FerroProperty::register::<Visual, _>("BackdropEffectCache", BackdropEffectCache::Default)
        }
    );

    ferro_property!(
        /// Defines the `OpacityMask` property.
        pub fn opacity_mask_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
            FerroProperty::register::<Visual, _>("OpacityMask", None)
        }
    );

    ferro_property!(
        /// Defines the `RenderTransform` property.
        pub fn render_transform_property() -> StyledProperty<Option<Rc<dyn ITransform>>> {
            FerroProperty::register::<Visual, _>("RenderTransform", None)
        }
    );

    ferro_property!(
        /// Defines the `RenderTransformOrigin` property.
        pub fn render_transform_origin_property() -> StyledProperty<RelativePoint> {
            FerroProperty::register::<Visual, _>("RenderTransformOrigin", RelativePoint::CENTER)
        }
    );

    ferro_property!(
        /// Defines the `IsVisible` property.
        pub fn is_visible_property() -> StyledProperty<bool> {
            FerroProperty::register::<Visual, _>("IsVisible", true)
        }
    );

    ferro_property!(
        /// Defines the `Opacity` property.
        pub fn opacity_property() -> StyledProperty<f64> {
            FerroProperty::register::<Visual, _>("Opacity", 1.0)
        }
    );

    ferro_property!(
        /// Defines the `HasMirrorTransform` property.
        pub fn has_mirror_transform_property() -> DirectProperty<Visual, bool> {
            FerroProperty::register_direct::<Visual, _>("HasMirrorTransform", |o| o.has_mirror_transform(), None, false)
        }
    );

    ferro_property!(
        /// Defines the `FlowDirection` attached property.
        pub fn flow_direction_property() -> AttachedProperty<FlowDirection> {
            FerroProperty::register_attached_with::<Visual, Visual, _>(
                "FlowDirection",
                StyledPropertyOptions::new(FlowDirection::LeftToRight).inherits(true),
            )
        }
    );

    ferro_property!(
        /// Defines the `VisualParent` property.
        pub fn visual_parent_property() -> DirectProperty<Visual, Option<Ref<Visual>>> {
            FerroProperty::register_direct::<Visual, _>("VisualParent", |o| o.visual_parent(), None, None)
        }
    );

    ferro_property!(
        /// Defines the `ZIndex` property.
        pub fn z_index_property() -> StyledProperty<i32> {
            FerroProperty::register::<Visual, _>("ZIndex", 0)
        }
    );
} }

impl Visual {
    /// Refreshes only the restored simulation fields from their current UI
    /// sources. Unclaimed composition properties and other owners stay untouched.
    pub(crate) fn update_simulation_restore_patch(
        &self,
        patch: &mut crate::rendering::composition::SimulationVisualPatch,
    ) {
        use crate::rendering::composition::SimulationEffectUpdate;
        if patch.offset.is_some() { patch.offset = Some(self.composition_offset(false)); }
        if patch.translation.is_some() {
            if let Some(translation) = self.composition_translation() { patch.translation = Some(translation); }
        }
        if patch.opacity.is_some() { patch.opacity = Some(self.opacity() as f32); }
        if !matches!(patch.effect, SimulationEffectUpdate::Keep) {
            patch.effect = self.effect().as_ref()
                .map(crate::media::EffectExtensions::to_immutable)
                .map_or(SimulationEffectUpdate::Clear, SimulationEffectUpdate::Set);
        }
        self.update_simulation_facade_restore_patch(patch);
    }

    /// The styled values [`Self::synchronize_composition_properties`] reads, kept while the value
    /// store of the visual is unchanged (none of the properties inherits).
    fn composition_styled_inputs(&self) -> CompositionStyledInputs {
        self.hot_composition_inputs.get(self.values().value_generation(), || self.read_composition_styled_inputs())
    }

    /// The values `composition_styled_inputs` keeps, read from the value store. Out of line: a
    /// reader finds the kept values, and carries only the comparison of the generations.
    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn read_composition_styled_inputs(&self) -> CompositionStyledInputs {
        CompositionStyledInputs {
            opacity: self.opacity() as f32,
            clip_to_bounds: self.clip_to_bounds(),
            has_clip: self.clip().is_some(),
            has_opacity_mask: self.opacity_mask().is_some(),
            has_cache_mode: self.cache_mode().is_some(),
            has_effect: self.effect().is_some(),
            has_backdrop_effect: self.backdrop_effect().is_some(),
            has_render_transform: self.render_transform().is_some(),
        }
    }

    /// What the class does when one of the properties it named has changed ([`on_property_changed`](crate::FerroObjectImpl::on_property_changed)).
    #[inline(never)]
    fn visual_property_changed(&self, change: &FerroPropertyChangedEventArgs<'_>) {
        const HANDLER: PropertyChangeHandler = PropertyChangeHandler::Visual;
        if change.is_for(HANDLER, Self::is_visible_property().as_property()) {
            if let Some(source) = self.presentation_source() {
                ways_changed(&*source);
            }
            let parent_state = self.visual_parent().is_none_or(|p| p.is_effectively_visible());
            self.update_is_effectively_visible(parent_state);
            if self.own_composition_visual().is_some() {
                self.invalidate_composition_properties();
            }
        } else if change.is_for(HANDLER, Self::shadow_property().as_property()) {
            let old = change.get_old_value::<Option<Ref<crate::media::Shadow>>>().flatten();
            let new = change.get_new_value::<Option<Ref<crate::media::Shadow>>>();
            self.on_shadow_changed(old.as_ref(), new.as_ref());
        } else if change.is_for(HANDLER, crate::styling::ThemeVariant::actual_theme_variant_property().as_property()) {
            // The shadow of the theme is drawn in the theme of the element.
            if self.may_cast_theme_shadow() {
                self.invalidate_visual();
            }
        } else if change.is_for(HANDLER, Self::flow_direction_property().as_property()) {
            self.invalidate_mirror_transform();
            if let Some(children) = self.visual_children.get() {
                for child in children.snapshot().iter() {
                    child.invalidate_mirror_transform();
                }
            }
        }
    }

    fn static_constructor() {
        PropertyChangeHandler::Visual.reacts_to(&[
            Self::is_visible_property().as_property(),
            Self::shadow_property().as_property(),
            crate::styling::ThemeVariant::actual_theme_variant_property().as_property(),
            Self::flow_direction_property().as_property(),
        ]);
        Self::affects_render::<Visual>(&[
            Self::clip_property().as_property(),
            Self::clip_to_bounds_property().as_property(),
            Self::opacity_mask_property().as_property(),
            Self::effect_property().as_property(),
            Self::backdrop_effect_property().as_property(),
            Self::backdrop_effect_bounds_source_property().as_property(),
            Self::backdrop_effect_cache_property().as_property(),
            Self::has_mirror_transform_property().as_property(),
        ]);
        // A visual draws in its own coordinates and its position reaches the compositor as the
        // offset of its composition visual: a change of position alone does not record the
        // drawing again, it synchronizes the composition properties (FerroUI deviation,
        // desktop-performance.md section 9.13; upstream's bounds affect render). A class whose
        // drawing reads its position names the bounds in its own `affects_render`.
        Self::bounds_property()
            .changed()
            .add_class_effect::<Visual>(16, |visual, e| visual.is_placed(e.get_old_value::<Rect>(), e.get_new_value::<Rect>()))
            .detach();
        Self::render_transform_property().changed().subscribe(Self::render_transform_changed).detach();
        // Opacity is a composition property: its change does not record the drawing again.
        Self::opacity_property()
            .changed()
            .add_class_effect::<Visual>(8, |sender, _| sender.invalidate_composition_properties())
            .detach();
        // The cache mode is a composition property too. Nothing followed its change before a
        // visual could be without a composition visual; a visual that gets a cache mode gets
        // one (section 9.41).
        Self::cache_mode_property()
            .changed()
            .add_class_effect::<Visual>(8, |sender, _| sender.invalidate_composition_properties())
            .detach();
        Self::clip_to_bounds_property()
            .changed()
            .subscribe(|change| {
                bump_geometry_version();
                // What a clip that ends left out is seen, or another one leaves it out.
                match change.sender().downcast_ref::<Visual>() {
                    Some(visual) if !visual.clip_to_bounds() => visual.look_again_at_what_is_left_out(),
                    _ => {}
                }
            })
            .detach();
        Self::render_transform_origin_property().changed().subscribe(|change| {
            if let Some(visual) = change.sender().downcast_ref::<Visual>() {
                visual.render_transform_value_changed();
            }
        }).detach();
        Self::z_index_property().changed().subscribe(|e| {
            let Some(sender) = e.sender().downcast_ref::<Visual>() else { return };
            let parent = sender.visual_parent();
            if let Some(parent) = &parent {
                if sender.z_index() != 0 {
                    parent.has_non_uniform_z_index_children.set(true);
                }
            }
            sender.invalidate_visual();
            if let Some(parent) = &parent {
                if let Some(source) = parent.presentation_source() {
                    source.renderer().recalculate_children(parent);
                }
            }
        }).detach();
    }

    crate::ferro_construct!(Visual {
        base: StyledElement::construct(),
        bounds: Cell::new(Rect::default()),
        presentation_source: OptionCell::new(),
        visual_parent: OptionCell::new(),
        has_mirror_transform: Cell::new(false),
        has_render_transform: Cell::new(false),
        hot_is_visible: Default::default(),
        hot_composition_inputs: Default::default(),
        has_manipulation_transform: Cell::new(false),
        is_effectively_visible: Cell::new(true),
        has_non_uniform_z_index_children: Cell::new(false),
        visual_children: OnceCell::new(),
        rare_events: RareCell::new(),
        render_options: Cell::new(RenderOptions::default()),
        text_options: Cell::new(TextOptions::default()),
        composition_visual: OptionCell::new(),
        composition_item: OptionCell::new(),
        composition_visual_departed: Cell::new(false),
        composition_visual_handed_out: Cell::new(false),
        elided_state: Cell::new(0),
        child_composition_visual: OptionCell::new(),
        composition_extras: RareCell::new(),
        subscriptions: OptionCell::new(),
        renderer_sets: Cell::new(0),
    });

    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    // --- events -----------------------------------------------------------

    /// The events few visuals have a handler for, made when one is added.
    fn rare_events(&self) -> &RareEvents {
        self.rare_events.get_or_init(Default::default)
    }

    /// Raised when the control is attached to a rooted visual tree.
    pub fn attached_to_visual_tree(
        &self,
        handler: impl Fn(&VisualTreeAttachmentEventArgs) + 'static,
    ) -> Subscription {
        let token = self.rare_events().attached_to_visual_tree.add(Rc::new(handler));
        let weak = self.to_ref().downgrade();
        Subscription::new(Disposable::create(move || {
            if let Some(this) = weak.upgrade() {
                this.rare_events().attached_to_visual_tree.remove(token);
            }
        }))
    }

    /// Raised when the control is detached from a rooted visual tree.
    pub fn detached_from_visual_tree(
        &self,
        handler: impl Fn(&VisualTreeAttachmentEventArgs) + 'static,
    ) -> Subscription {
        let token = self.rare_events().detached_from_visual_tree.add(Rc::new(handler));
        let weak = self.to_ref().downgrade();
        Subscription::new(Disposable::create(move || {
            if let Some(this) = weak.upgrade() {
                this.rare_events().detached_from_visual_tree.remove(token);
            }
        }))
    }

    /// Raised when `is_effectively_visible` changes.
    pub fn is_effectively_visible_changed(&self, handler: impl Fn() + 'static) -> Subscription {
        let token = self.rare_events().is_effectively_visible_changed.add(Rc::new(handler));
        let weak = self.to_ref().downgrade();
        Subscription::new(Disposable::create(move || {
            if let Some(this) = weak.upgrade() {
                this.rare_events().is_effectively_visible_changed.remove(token);
            }
        }))
    }

    // --- properties -------------------------------------------------------

    /// The bounds of the control relative to its parent.
    #[inline(always)]
    pub fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    /// Where the bounds are in a visual.
    #[cfg(feature = "language-binding")]
    pub(crate) const BOUNDS_PLACE: usize = std::mem::offset_of!(Visual, bounds);

    /// Where a visual has what is above and below it.
    #[cfg(feature = "language-binding")]
    pub(crate) const TREE_PLACES: crate::language_binding::TreePlaces = crate::language_binding::TreePlaces {
        visual_parent: std::mem::offset_of!(Visual, visual_parent) as u32,
        presentation_source: std::mem::offset_of!(Visual, presentation_source) as u32,
        visual_children: std::mem::offset_of!(Visual, visual_children) as u32,
        has_mirror_transform: std::mem::offset_of!(Visual, has_mirror_transform) as u32,
        is_effectively_visible: std::mem::offset_of!(Visual, is_effectively_visible) as u32,
        ..StyledElement::TREE_PLACES
    };

    /// Sets the bounds of the control. Called by the layout system.
    pub fn set_bounds(&self, value: Rect) {
        // A layout pass sets this for every child, mostly to what it is: unchanged bounds do not
        // read the property, whose accessor may be a call (it depends on the inlining).
        if self.bounds.get() == value {
            return;
        }
        bump_geometry_version();
        self.look_again_at_what_is_left_out();
        let property = Self::bounds_property();
        let old = self.bounds.replace(value);
        self.raise_direct_property_changed(property, &old, &value);
    }

    /// The visual has other bounds: what the compositor reads, or what it draws, is made anew.
    pub(crate) fn is_placed(&self, old: Option<Rect>, new: Rect) {
        let resized = old.is_none_or(|old| old.size() != new.size());
        // The composition visuals below a visual that has none are positioned
        // through it (section 9.41).
        let state = self.elided_state.get();
        if state & ELIDED_OFFSET_THROUGH != 0 && old.is_none_or(|old| old.position() != new.position()) {
            self.elided_state.set(state | ELIDED_OFFSET_MOVED);
        }
        // A new size is a new drawing for most visuals. One whose drawing does not
        // read its size draws what it drew: its size, and with it the clip to its
        // bounds, reaches the compositor as a property (section 9.87). A visual that
        // had no size is not asked: it gets its first one (every element of a tree
        // that is laid out for the first time), and is drawn.
        let redraws = resized
            && old.is_none_or(|old| {
                let old = old.size();
                old.width == 0.0 || old.height == 0.0 || self.resize_changes_drawing(old, new.size())
            });
        if redraws {
            self.invalidate_visual();
        } else if self.elided_state.get() & (ELIDED_SEEN | ELIDED_DEFERRED_OFFSCREEN | ELIDED_HAS_DEFERRED)
            != ELIDED_SEEN
            || self.has_composition_visual()
            || self.composition_item.is_some()
            || (self.elided_state.get() & ELIDED_OFFSET_MOVED != 0)
            // What it cuts may be followed by an adorner, and nothing of it drawn.
            || (resized && self.moves_places_below())
        {
            self.invalidate_composition_properties();
        }
    }

    /// O(1) compositor-only bounds translation for `ScrollContentPresenter` (#757): materializes
    /// a pixel-snapped `CompositionVisual` on this content host if needed, updates its bounds and
    /// compositor offset directly, and skips re-arranging any descendant rows.
    #[doc(hidden)]
    pub fn apply_scroll_offset_fast_path(&self, new_bounds: Rect) -> bool {
        let Some(comp) = self.composition_visual() else {
            return false;
        };
        if !comp.is_pixel_snapping_enabled() {
            comp.set_is_pixel_snapping_enabled(true);
        }
        let old = self.bounds.get();
        if old != new_bounds {
            self.bounds.set(new_bounds);
            bump_geometry_version();
            self.look_again_at_what_is_left_out();
            // Directly push the updated offset on the dedicated container visual so even
            // synchronous inspection sees the new offset immediately, then queue a lightweight
            // properties-dirty sync (no re-record, no child walk).
            let offset = self.composition_offset(false);
            if !comp.has_simulation_override(CompositionVisual::SIMULATION_OFFSET) && comp.offset() != offset {
                comp.set_offset(offset);
            }
            if let Some(source) = self.presentation_source() {
                source.renderer().add_dirty_properties(self);
            }
            self.raise_direct_property_changed(Self::bounds_property(), &old, &new_bounds);
        }
        true
    }

    /// The answer of a class that overrides `render` and not `resize_changes_drawing`: a
    /// drawing that is not known to ignore the size is made again for a new size (the fallback
    /// of the member in the class declaration).
    pub(crate) fn resize_redraws(&self, _old: crate::Size, _new: crate::Size) -> bool {
        true
    }

    /// Whether the control should be clipped to its bounds.
    pub fn clip_to_bounds(&self) -> bool {
        self.get_value(Self::clip_to_bounds_property())
    }

    pub fn set_clip_to_bounds(&self, value: bool) {
        self.set_value(Self::clip_to_bounds_property(), value)
    }

    /// The geometry clip for this visual.
    #[inline]
    pub fn clip(&self) -> Option<Ref<Geometry>> {
        self.get_value(Self::clip_property())
    }

    pub fn set_clip(&self, value: impl Into<Nullable<Geometry>>) {
        self.set_value(Self::clip_property(), value.into().0)
    }

    /// The cache mode of the visual.
    pub fn cache_mode(&self) -> Option<Ref<CacheMode>> {
        self.get_value(Self::cache_mode_property())
    }

    pub fn set_cache_mode(&self, value: impl Into<Nullable<CacheMode>>) {
        self.set_value(Self::cache_mode_property(), value.into().0)
    }

    /// The effect of the control.
    pub fn effect(&self) -> Option<Rc<dyn IEffect>> {
        self.get_value(Self::effect_property())
    }

    pub fn set_effect(&self, value: Option<Rc<dyn IEffect>>) {
        if value.is_some() {
            ferroui_compositor::ensure_compositor_hooks();
        }
        self.set_value(Self::effect_property(), value)
    }

    /// The effect applied to what is drawn behind the visual, before the visual
    /// itself is drawn.
    pub fn backdrop_effect(&self) -> Option<Rc<dyn IEffect>> {
        self.get_value(Self::backdrop_effect_property())
    }

    pub fn set_backdrop_effect(&self, value: Option<Rc<dyn IEffect>>) {
        if value.is_some() {
            ferroui_compositor::ensure_compositor_hooks();
        }
        self.set_value(Self::backdrop_effect_property(), value)
    }

    /// Which bounds of the visual the backdrop effect is limited to.
    pub fn backdrop_effect_bounds_source(&self) -> BackdropEffectBoundsSource {
        self.get_value(Self::backdrop_effect_bounds_source_property())
    }

    pub fn set_backdrop_effect_bounds_source(&self, value: BackdropEffectBoundsSource) {
        self.set_value(Self::backdrop_effect_bounds_source_property(), value)
    }

    /// Whether the backdrop effect keeps a snapshot of what is behind the visual, or reads it
    /// again on every draw; with `Default` the compositor chooses.
    pub fn backdrop_effect_cache(&self) -> BackdropEffectCache {
        self.get_value(Self::backdrop_effect_cache_property())
    }

    pub fn set_backdrop_effect_cache(&self, value: BackdropEffectCache) {
        self.set_value(Self::backdrop_effect_cache_property(), value)
    }

    /// The opacity mask of the control.
    pub fn opacity_mask(&self) -> Option<Rc<dyn IBrush>> {
        self.get_value(Self::opacity_mask_property())
    }

    pub fn set_opacity_mask(&self, value: Option<Rc<dyn IBrush>>) {
        self.set_value(Self::opacity_mask_property(), value)
    }

    /// The render transform of the control.
    pub fn render_transform(&self) -> Option<Rc<dyn ITransform>> {
        self.get_value(Self::render_transform_property())
    }

    pub fn set_render_transform(&self, value: Option<Rc<dyn ITransform>>) {
        self.set_value(Self::render_transform_property(), value)
    }

    /// The transform origin of the control.
    pub fn render_transform_origin(&self) -> RelativePoint {
        self.get_value(Self::render_transform_origin_property())
    }

    pub fn set_render_transform_origin(&self, value: RelativePoint) {
        self.set_value(Self::render_transform_origin_property(), value)
    }

    /// Whether this control and all its parents are visible.
    #[inline]
    pub fn is_effectively_visible(&self) -> bool {
        self.is_effectively_visible.get()
    }

    /// Whether this control is visible.
    pub fn is_visible(&self) -> bool {
        self.hot_is_visible.get(self.values().value_generation(), || self.get_value(Self::is_visible_property()))
    }

    pub fn set_is_visible(&self, value: bool) {
        self.set_value(Self::is_visible_property(), value)
    }

    /// The opacity of the control.
    // Inlined into its callers, as it was (pinned: the inlining shifted with the typed routes in
    // the codec, #997; property_subsystem::ControlRead).
    #[inline]
    pub fn opacity(&self) -> f64 {
        self.get_value(Self::opacity_property())
    }

    pub fn set_opacity(&self, value: f64) {
        self.set_value(Self::opacity_property(), value)
    }

    /// Whether `RenderTransform` has a value (not upstream: the transforms of the visual tree
    /// skip the property read when it has none).
    #[inline]
    pub(crate) fn has_render_transform(&self) -> bool {
        self.has_render_transform.get()
    }

    /// The manipulation transform of the visual (not upstream): a transform its parent applies
    /// to it after its render transform and before its position, about its top left corner. The
    /// scroll presenter of a zooming scroll viewer scales its content this way (WinUI applies the
    /// zoom of DirectManipulation to the content of a scroll viewer); it takes part in rendering,
    /// hit testing and the transforms between visuals as the render transform does. `None` by
    /// default.
    pub fn manipulation_transform(&self) -> Option<crate::Matrix> {
        if !self.has_manipulation_transform.get() {
            return None;
        }
        self.read_composition_extras(|extras| extras.manipulation_transform).flatten()
    }

    /// Sets [`manipulation_transform`](Self::manipulation_transform); the identity is no
    /// transform.
    pub fn set_manipulation_transform(&self, value: Option<crate::Matrix>) {
        let value = value.filter(|matrix| !matrix.is_identity());
        if self.manipulation_transform() == value {
            return;
        }
        self.has_manipulation_transform.set(value.is_some());
        self.with_composition_extras(|extras| extras.manipulation_transform = value);
        bump_geometry_version();
        self.invalidate_visual();
    }

    /// Whether the control is mirrored relative to its parent because of its
    /// flow direction.
    #[inline]
    pub fn has_mirror_transform(&self) -> bool {
        self.has_mirror_transform.get()
    }

    /// Sets the mirror transform flag.
    pub fn set_has_mirror_transform(&self, value: bool) {
        self.set_and_raise_cell(Self::has_mirror_transform_property(), &self.has_mirror_transform, value);
    }

    /// The text flow direction.
    pub fn flow_direction(&self) -> FlowDirection {
        self.get_value(Self::flow_direction_property())
    }

    pub fn set_flow_direction(&self, value: FlowDirection) {
        self.set_value(Self::flow_direction_property(), value)
    }

    /// Gets the value of the attached `FlowDirection` property on a visual.
    pub fn get_flow_direction(visual: &Visual) -> FlowDirection {
        visual.get_value(Self::flow_direction_property())
    }

    /// Sets the value of the attached `FlowDirection` property on a visual.
    pub fn set_flow_direction_on(visual: &Visual, value: FlowDirection) {
        visual.set_value(Self::flow_direction_property(), value)
    }

    /// The Z index of the control.
    ///
    /// Controls with a higher Z index appear in front of controls with a
    /// lower one. Among controls with the same value, order of appearance in
    /// the visual children decides.
    pub fn z_index(&self) -> i32 {
        self.get_value(Self::z_index_property())
    }

    pub fn set_z_index(&self, value: i32) {
        self.set_value(Self::z_index_property(), value)
    }

    /// The control's child visuals.
    pub fn visual_children(&self) -> &FerroList<Ref<Visual>> {
        self.visual_children.get_or_init(|| {
            let list = FerroList::new();
            list.set_reset_behavior(ResetBehavior::Remove);
            let weak = self.to_ref().downgrade();
            let validator_owner = weak.clone();
            list.set_validate(Some(Rc::new(move |item: &Ref<Visual>| {
                if let Some(parent) = item.visual_parent() {
                    let owner = validator_owner.upgrade();
                    crate::refuse!(
                        State,
                        return,
                        "The control {:?} already has a visual parent {:?} while trying to add it as a child of {:?}.",
                        item, parent, owner
                    );
                }
            })));
            list.add_collection_changed(Rc::new(move |e: &NotifyCollectionChangedEventArgs<'_, Ref<Visual>>| {
                if let Some(this) = weak.upgrade() {
                    this.visual_children_changed(e);
                }
            }));
            list
        })
    }

    /// The number of visual children, without creating the collection.
    #[inline]
    pub fn visual_children_count(&self) -> usize {
        self.visual_children.get().map_or(0, FerroList::count)
    }

    /// A snapshot of the visual children, without creating the collection.
    #[inline]
    pub fn visual_children_snapshot(&self) -> Option<Rc<Vec<Ref<Visual>>>> {
        self.visual_children.get().map(FerroList::snapshot)
    }

    /// The presentation source the visual is attached to.
    #[inline]
    pub fn presentation_source(&self) -> Option<Rc<dyn IPresentationSource>> {
        // SAFETY: to copy a counted handle runs no code of others, so nothing writes the cell while the handle is read.
        unsafe { self.presentation_source.peek() }.cloned()
    }

    /// [`presentation_source`](Self::presentation_source) where it is, without a handle.
    ///
    /// # Safety
    /// The visual neither leaves its tree nor comes into another one while the reference is used.
    #[inline]
    pub(crate) unsafe fn presentation_source_unheld(&self) -> Option<&Rc<dyn IPresentationSource>> {
        // SAFETY: the caller keeps writes away.
        unsafe { self.presentation_source.peek() }
    }

    /// The layout scaling of the presentation source the visual is attached
    /// to, read in place: layout asks for every element it rounds.
    #[inline]
    pub(crate) fn layout_scaling_of_presentation_source(&self) -> Option<f64> {
        self.presentation_source.handle().map(|source| source.layout_root_scaling())
    }

    /// The root of the visual tree, if the control is attached to one.
    pub fn visual_root(&self) -> Option<Ref<Visual>> {
        self.presentation_source().and_then(|s| s.root_visual())
    }

    /// The render options of the visual; see the accessors on
    /// [`RenderOptions`].
    #[inline]
    pub(crate) fn render_options(&self) -> RenderOptions {
        self.render_options.get()
    }

    pub(crate) fn set_render_options(&self, value: RenderOptions) {
        self.render_options.set(value);
        self.invalidate_visual();
    }

    /// The text options of the visual; see the accessors on
    /// [`TextOptions`].
    #[inline]
    pub(crate) fn text_options(&self) -> TextOptions {
        self.text_options.get()
    }

    pub(crate) fn set_text_options(&self, value: TextOptions) {
        self.text_options.set(value);
        self.invalidate_visual();
    }

    /// The composition visual of the visual, while it is attached to a
    /// visual tree rendered by a compositor.
    ///
    /// A visual that shows nothing itself has none until it is asked for here (section 9.41 of
    /// docs/porting/desktop-performance.md): it is created then, and so is the one of the
    /// visual parent, so that the offset and the parent of what is returned are those of the
    /// visual tree. [`has_composition_visual`](Self::has_composition_visual) and
    /// [`own_composition_visual`](Self::own_composition_visual) query without creating one or
    /// materializing the parent.
    pub fn composition_visual(&self) -> Option<CompositionDrawListVisual> {
        let composition_visual = match self.own_composition_visual() {
            Some(composition_visual) => composition_visual,
            None => self.materialize_composition_visual()?,
        };
        // What is given out here may be changed or held by the caller: it is not kept when the
        // visual leaves its tree (section 9.32).
        self.composition_visual_is_given_out();
        self.ensure_parent_composition_visual();
        Some(composition_visual)
    }

    /// The visual is an adorner of `adorned` from here on, or of none: the render thread shows it where that visual is, and with
    /// `is_clipped` cut by what clips that visual. The adorned visual needs no composition visual for it: where one has none, the adorner
    /// follows the place it has in the one that shows it (docs/porting/desktop-performance.md, section 9.228).
    #[doc(hidden)]
    pub fn adorn(&self, adorned: Option<&Visual>, is_clipped: bool) {
        let Some(own) = self.composition_visual() else { return };
        match adorned {
            Some(_) => self.follow(adorned),
            None => own.set_adorned_visual(None),
        }
        own.set_adorner_is_clipped(is_clipped);
    }

    pub(crate) fn follow(&self, adorned: Option<&Visual>) {
        if let Some(own) = self.own_composition_visual() {
            own.set_follows(adorned.is_some());
        }
        self.tell_renderer(|renderer, visual| renderer.adorner_follows(visual, adorned));
    }

    /// For an adorner: shows it over `adorned`. `false` where that is in no tree, and the adorner is shown as before.
    pub(crate) fn show_over(&self, adorned: &Visual) -> bool {
        let Some(own) = self.own_composition_visual().filter(|own| own.follows()) else { return false };
        let place = adorned.place_to_follow();
        if let Some((shown_by, place)) = &place {
            own.show_over(Some(&**shown_by), *place);
        }
        place.is_some()
    }

    /// This visual and those above it which need a composition visual of their own for what they set, and have none: one below them that has one is not where they put it.
    pub(crate) fn asking_to_be_shown_apart(&self) -> Vec<Ref<Visual>> {
        let mut asking = Vec::new();
        let mut above = Some(self.to_ref()).filter(|visual| visual.is_attached_to_visual_tree());
        while let Some(visual) = above {
            above = visual.visual_parent();
            if !visual.has_composition_visual() && visual.sets_what_a_composition_visual_applies() {
                asking.push(visual);
            }
        }
        asking
    }

    /// The composition visual that shows the visual, and where that is in it. The visual and those between the two are marked, as for the
    /// place of a composition visual: the update pass is told when one of them moves.
    fn place_to_follow(&self) -> Option<(CompositionDrawListVisual, AdornedPlace)> {
        if !self.is_attached_to_visual_tree() {
            return None;
        }
        if let Some(own) = self.own_composition_visual() {
            return Some((own, AdornedPlace::Itself));
        }
        let mut between: SmallVec<[Ref<Visual>; 16]> = SmallVec::new();
        let mut above = self.visual_parent()?;
        let shown_by = loop {
            if let Some(shown_by) = above.own_composition_visual() {
                break shown_by;
            }
            let next = above.visual_parent()?;
            between.push(std::mem::replace(&mut above, next));
        };
        // From above down to the visual, as `composition_offset` adds them.
        let (mut x, mut y) = (0.0, 0.0);
        let mut seen: Option<Rect> = None;
        for visual in between.iter().rev() {
            visual.elided_state.set(visual.elided_state.get() | ELIDED_OFFSET_THROUGH);
            let bounds = visual.bounds();
            (x, y) = (x + bounds.x, y + bounds.y);
            if visual.composition_styled_inputs().clip_to_bounds {
                let clip = Rect::new(x, y, bounds.width, bounds.height);
                seen = Some(seen.map_or(clip, |seen| seen.intersect(clip)));
            }
        }
        self.elided_state.set(self.elided_state.get() | ELIDED_OFFSET_THROUGH);
        let bounds = self.bounds();
        let corner = crate::Vector::new(x + bounds.x, y + bounds.y);
        debug_assert!(
            self.composition_offset(false) == crate::Vector3D::new(corner.x, corner.y, 0.0),
            "an adorner is not where the drawing of the visual it follows is"
        );
        Some((shown_by, AdornedPlace::Within { corner, seen }))
    }

    /// For a visual that got a composition visual just now: whether the places of visuals below it were told through it before.
    #[inline]
    pub(crate) fn is_between_composition_visuals(&self) -> bool {
        self.elided_state.get() & ELIDED_OFFSET_THROUGH != 0
    }

    /// For a visual without a composition visual that the update pass looks at: whether what is below it, and is told from one further up,
    /// is somewhere else since, may be cut otherwise, or is where a transform puts it that only a composition visual applies: a hidden visual gets none for it.
    pub(crate) fn moves_places_below(&self) -> bool {
        let state = self.elided_state.get();
        state & ELIDED_OFFSET_MOVED != 0
            || (state & ELIDED_OFFSET_THROUGH != 0
                && (state & ELIDED_CLIPS != 0
                    || self.composition_styled_inputs().clip_to_bounds
                    || self.sets_what_a_composition_visual_applies()))
    }

    /// Whether the visual has a composition visual of its own now. A visual attached to a tree
    /// that has none is shown by the composition visual of the nearest visual above it that has
    /// one: what the visual draws is an item of that composition visual
    /// ([`has_composition_item`](Self::has_composition_item)), and the composition visuals of
    /// the visuals under it are its children (docs/porting/desktop-performance.md, sections
    /// 9.41 and 9.42).
    #[inline]
    pub fn has_composition_visual(&self) -> bool {
        !self.composition_visual_departed.get() && self.composition_visual.is_some()
    }

    /// Whether what the visual draws is shown now by the composition visual of the nearest
    /// visual above it that has one, as an item of it: the visual has no composition visual of
    /// its own (docs/porting/desktop-performance.md, section 9.42).
    #[inline]
    pub fn has_composition_item(&self) -> bool {
        self.composition_item.handle().is_some_and(|item| !item.is_departed())
    }

    /// Whether visuals get their composition visuals on demand (the default), or each of them
    /// when it is attached to a visual tree.
    #[inline]
    pub fn composition_visuals_on_demand() -> bool {
        COMPOSITION_VISUALS_ON_DEMAND.load(Ordering::Relaxed)
    }

    /// Sets whether visuals get their composition visuals on demand. With `false` every visual
    /// has a composition visual from the moment it is attached to a visual tree, as upstream.
    /// It applies to the visuals attached from then on; it is meant to be set once, before the
    /// first window.
    pub fn set_composition_visuals_on_demand(value: bool) {
        COMPOSITION_VISUALS_ON_DEMAND.store(value, Ordering::Relaxed);
    }

    /// Children of this visual changed places: has what they and the ones between drew change places in the list that shows it, so that nothing
    /// else is listed again (section 9.128). `false` where it has to be: nothing was listed, the order is that of a Z index, or one of them has
    /// a composition visual.
    fn reorder_composition_items(&self, e: &NotifyCollectionChangedEventArgs<'_, Ref<Visual>>) -> bool {
        if self.has_non_uniform_z_index_children() {
            return false;
        }
        let Some(source) = self.presentation_source() else { return false };
        let Some(children) = self.visual_children_snapshot() else { return false };
        let count = e.new_items.len();
        let between = match (usize::try_from(e.old_starting_index), usize::try_from(e.new_starting_index)) {
            (Ok(old), Ok(new)) => {
                // The place in `e` of what moved towards the end is that of its last item (`FerroList::move_range`). Its first item can be
                // before the old place even so, where more of them moved than the places in between.
                let first = if new > old { (new + 1).checked_sub(count) } else { Some(new) };
                first.and_then(|first| children.get(old.min(first)..old.max(first) + count))
            }
            // Not said, as for an order that was made anew.
            _ => None,
        };
        let Some(between) = between else { return false };
        let above = if self.has_composition_visual() { None } else { self.nearest_composition_ancestor() };
        let holder: &Visual = above.as_deref().unwrap_or(self);
        let Some(shown) = holder.own_composition_visual().filter(|_| holder.composition_children_listed()) else {
            return false;
        };
        let mut entries = Vec::new();
        for child in between {
            child.collect_composition_entry(&mut entries);
        }
        let items: Option<Vec<_>> = entries
            .into_iter()
            .map(|entry| match entry {
                CompositionEntry::Item(_, item) => Some(item),
                CompositionEntry::Visual(_) => None,
            })
            .collect();
        if !items.is_some_and(|items| shown.reorder_draw_items(&items)) {
            return false;
        }
        source.renderer().children_reordered(self);
        true
    }

    /// The nearest visual above this one that has a composition visual.
    pub(crate) fn nearest_composition_ancestor(&self) -> Option<Ref<Visual>> {
        let mut parent = self.visual_parent();
        while let Some(ancestor) = parent {
            if ancestor.has_composition_visual() {
                return Some(ancestor);
            }
            parent = ancestor.visual_parent();
        }
        None
    }

    /// Whether the visual needs a composition visual of its own for something other than its
    /// drawing: it is the root, it sets something the compositor applies (a transform, an
    /// opacity, a geometry clip, an effect, a cache mode, options, its visibility), it uses the
    /// composition API, it answers hit tests itself, it clips more than a few drawings to its
    /// bounds, or it has many children. A visual that needs none and draws nothing has none
    /// (section 9.41).
    pub(crate) fn needs_own_composition_visual(&self) -> bool {
        self.sets_what_a_composition_visual_applies()
            || (self.clips_visuals() && !self.clips_few_drawings())
            || self.visual_children_count() > LISTED_CHILDREN
    }

    /// Whether the visual clips visuals under it to its bounds.
    #[inline]
    pub(crate) fn clips_visuals(&self) -> bool {
        self.visual_children_count() != 0 && self.composition_styled_inputs().clip_to_bounds
    }

    /// For a visual that clips to its bounds: whether what is under it is a few visuals that are
    /// drawn as items. Its clip is then one of its own item, which cuts theirs (section 9.115).
    fn clips_few_drawings(&self) -> bool {
        // It was listed so. What came below since is found when it is listed again.
        self.composition_item.with(|item| item.is_some_and(|item| item.below() != 0))
            || self.has_only_drawings_below(&mut { CLIPPED_NODES })
    }

    fn has_only_drawings_below(&self, left: &mut u32) -> bool {
        let Some(children) = self.visual_children_snapshot() else { return true };
        children.iter().all(|child| {
            *left != 0
                && {
                    *left -= 1;
                    !child.has_composition_visual() && !child.sets_what_a_composition_visual_applies()
                }
                && child.has_only_drawings_below(left)
        })
    }

    /// Whether the visual clips what is below it to its bounds, or not, unlike when the
    /// composition visual that shows it listed that.
    pub(crate) fn clip_is_not_as_listed(&self) -> bool {
        self.visual_children_count() != 0
            && self.composition_styled_inputs().clip_to_bounds != (self.elided_state.get() & ELIDED_CLIPS != 0)
    }

    /// What of a visual only a composition visual of its own can show.
    fn sets_what_a_composition_visual_applies(&self) -> bool {
        if !Self::composition_visuals_on_demand()
            || !self.visual_parent.is_some()
            || self.composition_extras.get().is_some()
            || self.child_composition_visual.is_some()
            || self.has_mirror_transform.get()
            || self.has_manipulation_transform.get()
            || self.render_options.get() != RenderOptions::default()
            || self.text_options.get() != TextOptions::default()
        {
            return true;
        }
        let inputs = self.composition_styled_inputs();
        inputs.opacity != 1.0
            || inputs.has_clip
            || inputs.has_opacity_mask
            || inputs.has_cache_mode
            || inputs.has_effect
            || inputs.has_backdrop_effect
            || inputs.has_render_transform
            || self.requires_composition_visual()
            || self.has_custom_hit_test()
    }

    /// Whether something outside the synchronisation of the visual tree may read or animate the
    /// composition visual: it was handed out, or the visual has state of the composition API.
    #[inline]
    fn is_composition_observable(&self) -> bool {
        self.composition_visual_handed_out.get() || self.composition_extras.get().is_some()
    }

    /// Gives the visual parent a composition visual when it has none.
    fn ensure_parent_composition_visual(&self) {
        if let Some(parent) = self.visual_parent() {
            if !parent.has_composition_visual() {
                parent.materialize_composition_visual();
            }
        }
    }

    /// Creates the composition visual of a visual that is attached to a tree without one, and
    /// tells the renderer, which places it in the composition tree (section 9.41). `None` when
    /// the visual is in no tree rendered by a compositor.
    pub(crate) fn materialize_composition_visual(&self) -> Option<CompositionDrawListVisual> {
        if self.composition_visual_departed.get() {
            return None;
        }
        let existing = self.composition_visual.get();
        if existing.is_some() {
            return existing;
        }
        let source = self.presentation_source()?;
        let renderer = source.renderer();
        let compositor = renderer.compositor()?;
        let created = self.attach_to_compositor_core(&compositor, Some(&*renderer));
        renderer.composition_visual_materialized(self);
        Some(created)
    }

    /// The offset of the composition visual of the visual: its position in the nearest visual
    /// above it that has a composition visual (section 9.41). With `mark`, the visuals between
    /// the two remember that an offset was computed through them.
    ///
    /// The positions are added from the visual that has the composition visual down to this one,
    /// so that the position of a visual in between is a term of the sum, which
    /// [`composition_item_placement`](Self::composition_item_placement) keeps for the visuals
    /// below it: both give the same number, to the last bit.
    pub(crate) fn composition_offset(&self, mark: bool) -> crate::Vector3D {
        let bounds = self.bounds();
        let (x, y) = self.visual_parent().map_or((0.0, 0.0), |parent| parent.elided_origin(mark));
        crate::Vector3D::new(x + bounds.x, y + bounds.y, 0.0)
    }

    /// Where the visual is in the nearest visual above it that has a composition visual; nothing
    /// is added for a visual that has a composition visual, or that is out of the tree.
    fn elided_origin(&self, mark: bool) -> (f64, f64) {
        if self.has_composition_visual() || !self.is_attached_to_visual_tree() {
            return (0.0, 0.0);
        }
        let (x, y) = self.visual_parent().map_or((0.0, 0.0), |parent| parent.elided_origin(mark));
        if mark {
            self.elided_state.set(self.elided_state.get() | ELIDED_OFFSET_THROUGH);
        }
        let position = self.bounds();
        (x + position.x, y + position.y)
    }

    /// For a visual without a composition visual: the nearest visual above it that has one, whose
    /// composition visual shows what this one draws as an item, and where the item is in it:
    /// [`nearest_composition_ancestor`](Self::nearest_composition_ancestor) and
    /// [`composition_offset`](Self::composition_offset) with `mark`, in one walk that ends at the
    /// first visual `placements` knows (section 9.47). The answer is that of the parent and the bounds of the visual, and
    /// `placements` has the one of the parent that was asked for last at hand (section 9.135).
    pub(crate) fn composition_item_placement(
        &self,
        placements: &mut CompositionItemPlacements,
    ) -> Option<CompositionItemPlacement> {
        placements.validate();
        let bounds = self.bounds();
        let of_visual = |below: &CompositionItemPlacement| CompositionItemPlacement {
            holder: below.holder.clone(),
            position: (below.position.0 + bounds.x, below.position.1 + bounds.y),
            offset: (below.offset.0 + bounds.x, below.offset.1 + bounds.y),
        };
        // SAFETY: the handle of the parent is compared, which writes nothing.
        let known = unsafe { self.visual_parent.peek() }.and_then(|parent| placements.last_below(parent)).map(of_visual);
        let CompositionItemPlacement { holder, position, offset } = match known {
            Some(placement) => placement,
            None => {
                let parent = self.visual_parent()?;
                placements.walk();
                let below = Self::placement_below(&parent, placements)?;
                #[cfg(test)]
                {
                    placements.searches += 1;
                }
                let placement = of_visual(&below);
                // As in the map, nothing is kept for a visual out of the tree.
                if parent.is_attached_to_visual_tree() {
                    placements.last = Some((parent.downgrade(), below));
                }
                placement
            }
        };
        debug_assert!(
            self.nearest_composition_ancestor().is_some_and(|ancestor| ancestor.ptr_eq(&holder))
                && self.composition_offset(false) == crate::Vector3D::new(position.0, position.1, 0.0)
                && self.composition_item_offset(false) == offset,
            "the placement kept for the visuals below a visual is not the one a walk gives"
        );
        Some(CompositionItemPlacement { holder, position, offset })
    }

    /// Whether the clip of the item of the visual cuts the ones below, which are placed in the visual then (section 9.130).
    #[inline]
    fn holds_composition_items(&self) -> bool {
        // SAFETY: the item is asked for a number, which writes nothing.
        unsafe { self.composition_item.peek() }.is_some_and(|item| item.holds_others())
    }

    /// Where the item of the visual is in the nearest visual around it whose item cuts it, or in the one whose
    /// composition visual shows it. `mark` as for [`composition_offset`](Self::composition_offset), whose sum this is
    /// from another visual on.
    fn composition_item_offset(&self, mark: bool) -> (f64, f64) {
        let bounds = self.bounds();
        let (x, y) = self.visual_parent().map_or((0.0, 0.0), |parent| parent.composition_item_origin(mark));
        (x + bounds.x, y + bounds.y)
    }

    /// What the places of the items below the visual are told from, as seen from the visual.
    fn composition_item_origin(&self, mark: bool) -> (f64, f64) {
        if self.has_composition_visual() || !self.is_attached_to_visual_tree() || self.holds_composition_items() {
            return (0.0, 0.0);
        }
        if mark {
            self.elided_state.set(self.elided_state.get() | ELIDED_OFFSET_THROUGH);
        }
        self.composition_item_offset(mark)
    }

    /// The clip of the item of the visual began to cut the items below, or cuts them no more: their places are told
    /// from the visual, or from the one around it, from here on.
    fn place_composition_items_below(&self) {
        bump_composition_holder_version();
        self.place_composition_items_from(self.composition_item_origin(true));
    }

    fn place_composition_items_from(&self, origin: (f64, f64)) {
        let Some(children) = self.visual_children_snapshot() else { return };
        for child in children.iter().filter(|child| !child.has_composition_visual()) {
            let bounds = child.bounds();
            let offset = (origin.0 + bounds.x, origin.1 + bounds.y);
            if let Some(item) = child.composition_item() {
                item.set_offset(offset);
            }
            if !child.holds_composition_items() {
                child.elided_state.set(child.elided_state.get() | ELIDED_OFFSET_THROUGH);
                child.place_composition_items_from(offset);
            }
        }
    }

    /// The visual that shows what is below `visual`, and where `visual` is in it: `visual` itself
    /// when it has a composition visual.
    fn placement_below(
        visual: &Ref<Visual>,
        placements: &mut CompositionItemPlacements,
    ) -> Option<CompositionItemPlacement> {
        let at_its_corner = |holder| CompositionItemPlacement { holder, position: (0.0, 0.0), offset: (0.0, 0.0) };
        if visual.has_composition_visual() {
            return Some(at_its_corner(visual.clone()));
        }
        if !visual.is_attached_to_visual_tree() {
            // Nothing is positioned through a visual out of the tree, and nothing is kept for it.
            return visual.nearest_composition_ancestor().map(at_its_corner);
        }
        let key = &**visual as *const Visual as usize;
        if let Some(placement) = placements.below.get(&key) {
            return Some(placement.clone());
        }
        let CompositionItemPlacement { holder, position: (x, y), offset } =
            Self::placement_below(&visual.visual_parent()?, placements)?;
        // An entry says that offsets of the visuals below were computed through the visual, as
        // the mark does: the mark is taken away where the entries are dropped (the visual gets a
        // composition visual, or leaves its tree).
        visual.elided_state.set(visual.elided_state.get() | ELIDED_OFFSET_THROUGH);
        let bounds = visual.bounds();
        let position = (x + bounds.x, y + bounds.y);
        let offset = match visual.holds_composition_items() {
            true => (0.0, 0.0),
            false => (offset.0 + bounds.x, offset.1 + bounds.y),
        };
        let placement = CompositionItemPlacement { holder, position, offset };
        placements.keep(key, placement.clone());
        Some(placement)
    }

    /// Writes the offset of the composition visual again, or the one of the item: a visual above that has no
    /// composition visual moved, or got one.
    ///
    /// `position` is where the parent of the visual is in the nearest visual above that has a
    /// composition visual ([`elided_origin`](Self::elided_origin)), and `offset` what the place of an item is told
    /// from ([`composition_item_origin`](Self::composition_item_origin)): the walk down the visuals
    /// that moved carries them, so no visual walks up for them (section 9.47).
    fn synchronize_composition_offset(&self, position: (f64, f64), offset: (f64, f64)) {
        let bounds = self.bounds();
        if let Some(comp) = self.own_composition_visual() {
            let position = crate::Vector3D::new(position.0 + bounds.x, position.1 + bounds.y, 0.0);
            debug_assert!(
                self.composition_offset(false) == position,
                "the offset carried down the visuals is not the one a walk up gives"
            );
            if !comp.has_simulation_override(CompositionVisual::SIMULATION_OFFSET) && comp.offset() != position {
                comp.set_offset(position);
            }
        } else if let Some(item) = self.composition_item.get() {
            let offset = (offset.0 + bounds.x, offset.1 + bounds.y);
            debug_assert!(
                self.composition_item_offset(false) == offset,
                "the place carried down the visuals is not the one a walk up gives"
            );
            item.set_offset(offset);
        }
    }

    /// Writes the offsets of the composition visuals nearest below this visual again, and the places of the items
    /// that are told from above it. `false`
    /// when it stopped because there are more of them than `visuals_left`, or more visuals on
    /// the way than `nodes_left`.
    ///
    /// `position` is where this visual is in the nearest visual above that has a composition
    /// visual, or this visual itself when it has one, and `offset` where it is in what the items below are told from.
    fn synchronize_composition_offsets_below(
        &self,
        position: (f64, f64),
        offset: (f64, f64),
        visuals_left: &mut u32,
        nodes_left: &mut u32,
    ) -> bool {
        let Some(children) = self.visual_children_snapshot() else { return true };
        for child in children.iter() {
            if *nodes_left == 0 {
                return false;
            }
            *nodes_left -= 1;
            let has_composition_visual = child.has_composition_visual();
            // What a visual without a composition visual drew is positioned as a composition
            // visual is (section 9.42).
            if has_composition_visual || child.composition_item.is_some() {
                if *visuals_left == 0 {
                    return false;
                }
                *visuals_left -= 1;
                child.synchronize_composition_offset(position, offset);
            }
            // Only items are below one that holds them, and they are placed in it (section 9.130).
            if !has_composition_visual
                && child.elided_state.get() & ELIDED_OFFSET_THROUGH != 0
                && !child.holds_composition_items()
            {
                // As `elided_origin` adds them: nothing for a visual out of the tree.
                let bounds = if child.is_attached_to_visual_tree() { Some(child.bounds()) } else { None };
                let below = |(x, y)| bounds.map_or((0.0, 0.0), |bounds| (x + bounds.x, y + bounds.y));
                if !child.synchronize_composition_offsets_below(below(position), below(offset), visuals_left, nodes_left) {
                    return false;
                }
            }
        }
        true
    }

    /// For a visual that has a composition visual: the composition visuals below it that were
    /// positioned through it while it had none are positioned in it (section 9.41). What was left out below it is looked at again when the
    /// composition visual shows it elsewhere than the layout put it.
    pub(crate) fn settle_composition_offsets(&self) {
        const ELIDED_OFFSET_MASK: u8 = ELIDED_OFFSET_THROUGH | ELIDED_OFFSET_MOVED | ELIDED_SEEN;
        let state = self.elided_state.get();
        if state & (ELIDED_OFFSET_MASK | ELIDED_HAS_DEFERRED) == 0 {
            return;
        }
        if state & ELIDED_HAS_DEFERRED != 0 && self.is_shown_otherwise() {
            self.leave_nothing_out_below();
        }
        let state = self.elided_state.get();
        self.elided_state.set(state & !ELIDED_OFFSET_MASK);
        if state & ELIDED_OFFSET_THROUGH != 0 {
            let (mut visuals, mut nodes) = (u32::MAX, u32::MAX);
            let (position, offset) = (self.elided_origin(true), self.composition_item_origin(true));
            self.synchronize_composition_offsets_below(position, offset, &mut visuals, &mut nodes);
        }
    }

    /// For a visual without a composition visual, in the update pass of its renderer: the
    /// composition visuals below it follow a change of its position. `false` when there are
    /// too many of them: the renderer then gives the visual a composition visual, whose offset
    /// is the one thing a later move changes.
    ///
    /// Where the visual is comes from `placements`, which the pass keeps for the visuals above
    /// the ones it records and moves (section 9.47).
    pub(crate) fn move_composition_offsets_below(&self, placements: &mut CompositionItemPlacements) -> bool {
        let state = self.elided_state.get();
        if state & ELIDED_OFFSET_MOVED == 0 {
            return true;
        }
        self.elided_state.set(state & !ELIDED_OFFSET_MOVED);
        if self.holds_composition_items() {
            // What is in its clip is placed in it and moved with it (section 9.130).
            return true;
        }
        // As `elided_origin(true)` of the visual gives it.
        let (position, offset) = if self.has_composition_visual() || !self.is_attached_to_visual_tree() {
            ((0.0, 0.0), (0.0, 0.0))
        } else {
            self.elided_state.set(self.elided_state.get() | ELIDED_OFFSET_THROUGH);
            self.composition_item_place(placements)
        };
        debug_assert!(
            position == self.elided_origin(false) && offset == self.composition_item_origin(false),
            "the origin kept for a visual is not the one a walk gives"
        );
        let (mut visuals, mut nodes) = (ELIDED_MOVE_VISUALS, ELIDED_MOVE_NODES);
        self.synchronize_composition_offsets_below(position, offset, &mut visuals, &mut nodes)
    }

    /// Where the visual is in the nearest visual above it that has a composition visual, and where its item is
    /// placed: [`composition_offset`](Self::composition_offset) and
    /// [`composition_item_offset`](Self::composition_item_offset) with the mark, from `placements`.
    fn composition_item_place(&self, placements: &mut CompositionItemPlacements) -> ((f64, f64), (f64, f64)) {
        match self.composition_item_placement(placements) {
            Some(CompositionItemPlacement { position, offset, .. }) => (position, offset),
            None => {
                let position = self.composition_offset(true);
                ((position.x, position.y), self.composition_item_offset(true))
            }
        }
    }

    /// The update pass of the renderer saw the visual without a composition visual: its bounds
    /// are those of a layout pass from here on.
    #[inline]
    pub(crate) fn mark_seen_without_composition_visual(&self) {
        self.elided_state.set(self.elided_state.get() | ELIDED_SEEN);
    }

    /// Whether an update pass saw the visual without a composition visual.
    #[inline]
    pub(crate) fn was_seen_without_composition_visual(&self) -> bool {
        self.elided_state.get() & ELIDED_SEEN != 0
    }

    /// Whether the child composition visuals and the items of the composition visual of the
    /// visual are those of the visual tree below it: they were listed, and nothing that decides
    /// them changed since. The update pass of the renderer does not list them again for a
    /// visual that is only drawn again (section 9.42).
    #[inline]
    pub(crate) fn composition_children_listed(&self) -> bool {
        self.elided_state.get() & CHILDREN_LISTED != 0
    }

    /// Something that decides what the composition visual of the visual shows below it changed
    /// (a visual child, the order of the children, a composition visual or an item below it):
    /// the next synchronisation lists it again.
    #[inline]
    pub(crate) fn forget_composition_children(&self) {
        let state = self.elided_state.get();
        if state & CHILDREN_LISTED != 0 {
            self.elided_state.set(state & !CHILDREN_LISTED);
        }
    }

    /// The visual that is shown by `composition_visual`.
    fn shown_by(composition_visual: &Rc<CompositionVisual>) -> Option<Ref<Visual>> {
        CompositionDrawListVisual::from_visual(composition_visual)?.visual()
    }

    /// Whether `composition_visual` shows what is below its visual, but for what is noted: the visual is in its tree and is not to be listed again.
    fn is_listed_for(composition_visual: &Rc<CompositionVisual>) -> bool {
        Self::shown_by(composition_visual).is_some_and(|visual| visual.composition_children_listed())
    }

    /// The visual shows something else, or what is below it does: a visual child of it came or left, or an item of it. The composition visual
    /// that shows it lists the child of its visual again that this one is, or is below, and keeps the rest of its list (section 9.134).
    /// Returns the visual of that composition visual. A visual with a composition visual of its own is one entry of the list above it,
    /// whatever is below it.
    pub(crate) fn note_shown_again(&self) -> Option<Ref<Visual>> {
        if self.has_composition_visual() {
            return None;
        }
        self.note_shown_apart()
    }

    /// The visual got a composition visual, which is one entry of the list above it in place of what it and the visuals below it showed there: as
    /// [`note_shown_again`](Self::note_shown_again).
    pub(crate) fn note_shown_apart(&self) -> Option<Ref<Visual>> {
        let mut child = self.to_ref();
        loop {
            let parent = child.visual_parent()?;
            if parent.has_composition_visual() {
                if parent.composition_children_listed() {
                    let near = parent.own_composition_visual().and_then(|shown| {
                        let list = shown.draw_items()?;
                        let index = child.first_index_in_list().or_else(|| list.last_that_left())?;
                        // Its item is about as far in the list as it is among the children.
                        Some(index * parent.visual_children_count() / list.count().max(1))
                    });
                    parent.note_shown_child(&child, near);
                }
                return Some(parent);
            }
            child = parent;
        }
    }

    /// Where the first item of the visual and those below it is in the list of the visual above, where that is one of the first few looked at.
    fn first_index_in_list(&self) -> Option<usize> {
        let mut visual = self.to_ref();
        for _ in 0..8 {
            if let Some(index) = visual.composition_item().and_then(|item| item.index_in_list()) {
                return Some(index);
            }
            let first = visual.visual_children_snapshot()?.first()?.clone();
            if first.has_composition_visual() {
                return None;
            }
            visual = first;
        }
        None
    }

    /// `child`, a child visual of the composition visual of another visual, is to go from it, since its visual leaves its tree.
    fn note_child_visual_left(child: &Rc<CompositionVisual>) {
        let Some(around) = child.parent() else { return };
        let Some(visual) = Self::shown_by(&around).filter(|visual| visual.composition_children_listed()) else { return };
        match visual.own_composition_visual().as_ref().and_then(|shown| visual.list_to_note_in(shown)) {
            // A look at each child visual finds those that are noted.
            Some(list) if (list.noted_count().1 + 1) * 2 <= around.children().count() => list.note_left_visual(child),
            _ => visual.forget_composition_children(),
        }
    }

    /// The list of `shown`, the composition visual of the visual, that has the notes of what changes below. A long panel whose children showed nothing
    /// until now, or composition visuals alone, has none yet: it gets one, since all of its children would be looked at for the one that changed.
    fn list_to_note_in<'a>(&self, shown: &'a CompositionDrawListVisual) -> Option<&'a DrawItemList> {
        match self.visual_children_count() > LISTED_CHILDREN && shown.holds_drawing_items() {
            true => Some(shown.draw_items_or_empty()),
            false => shown.draw_items(),
        }
    }

    /// Children of the visual came.
    fn note_new_children(&self, e: &NotifyCollectionChangedEventArgs<'_, Ref<Visual>>) {
        if !self.has_composition_visual() {
            self.note_shown_again();
            return;
        }
        for (near, child) in (e.new_starting_index.max(0) as usize..).zip(e.new_items) {
            self.note_shown_child(child, Some(near));
        }
    }

    /// `child`, a visual child of this visual that is about the one at `near` if that is known, is to be listed again by the composition visual of
    /// this visual.
    fn note_shown_child(&self, child: &Ref<Visual>, near: Option<usize>) {
        if !self.composition_children_listed() {
            return;
        }
        // A child that is listed by itself costs about what two in the whole list do: the ones around it are looked at for its place.
        match self.own_composition_visual().as_ref().and_then(|shown| self.list_to_note_in(shown)) {
            Some(list) if (list.noted_count().0 + 1) * 2 <= self.visual_children_count() => {
                list.note_child_owner(owner_slot_for_visual(child), near)
            }
            _ => self.forget_composition_children(),
        }
    }

    /// Has the composition visual of the visual show what is below the visual now, where something of that changed since it was listed.
    pub(crate) fn update_composition_children(&self) {
        if self.composition_children_listed() {
            let noted = self.own_composition_visual().and_then(|shown| shown.draw_items()?.take_noted());
            if noted.is_none_or(|noted| self.list_noted_children(&noted).is_some()) {
                #[cfg(all(debug_assertions, not(feature = "perf-counters")))]
                self.assert_composition_children_listed();
                return;
            }
        }
        self.synchronize_composition_child_visuals();
    }

    /// Lists what was noted again, and leaves the rest of the list as it is, the drawings and the child visuals alike (sections 9.134 and 9.230).
    /// `None` where the whole of it has to be made: the order is that of a Z index, or something else below the visual is not listed as it is.
    fn list_noted_children(&self, noted: &NotedChanges) -> Option<()> {
        let shown = self.own_composition_visual()?;
        let list = shown.draw_items()?;
        let children = self.visual_children_snapshot()?;
        if self.has_non_uniform_z_index_children() || !shown.holds_drawing_items() {
            return None;
        }

        let places = self.places_of_noted(&children, &noted.children)?;

        // What each of the noted children shows: its entries end at the number beside its place. Those that are to have a composition visual are listed as
        // what they become; one that gets it outside of an update pass is put into the list there, so where all of them go is looked for after that.
        let (mut entries, mut needed) = (Vec::new(), Vec::new());
        let mut places_and_ends: SmallVec<[(usize, usize); 4]> = SmallVec::with_capacity(places.len());
        for place in places {
            children[place].list_composition_entry(&mut entries, &mut needed);
            places_and_ends.push((place, entries.len()));
        }
        for visual in needed {
            visual.materialize_composition_visual()?;
        }

        let visuals = shown.children();
        // Those that are shown after what is below the visual stay there.
        let own = visuals.count().checked_sub(self.other_composition_children(&shown).len())?;
        // The items and the child visuals before `entry`, and after it. What is looked for is in the order of the list, so all of it is found in one walk
        // over the child visuals.
        let mut from = 0;
        let mut around = |entry: &CompositionEntry| match entry {
            CompositionEntry::Item(_, item) => {
                let index = item.index() as usize;
                let children = list.children_before(index).min(own);
                list.item_at(index).is_some_and(|listed| Rc::ptr_eq(&listed, item)).then_some(((index, children), (index + 1, children)))
            }
            CompositionEntry::Visual(visual) => {
                let index = visuals.index_from(from, &*visual.own_composition_visual()?)?;
                from = index;
                // Its shadow is shown just before it.
                let shadow = visual.theme_shadow_visual().filter(|shadow| index > 0 && Rc::ptr_eq(&visuals.get(index - 1), shadow.visual()));
                let items = list.position(index);
                Some(((items, index - usize::from(shadow.is_some())), (items, index + 1)))
            }
        };
        // Finding a neighbour that shows something goes over no more children than the whole list has.
        let mut looks = children.len();
        let mut edits: Vec<ReplacedEntries> = Vec::new();
        let (mut entries, mut taken) = (entries.into_iter(), 0);
        let mut places = places_and_ends.into_iter().peekable();
        while let Some((first, mut count)) = places.next() {
            let start = match Self::last_shown(&children[..first], &mut looks)? {
                None => (0, 0),
                Some(before) => around(&before)?.1,
            };
            let mut last = first;
            // Up to the next child that shows something and is not noted.
            let end = loop {
                let next = places.peek().map_or(children.len(), |(place, _)| *place);
                if let Some(after) = Self::first_shown(&children[last + 1..next], &mut looks)? {
                    break around(&after)?.0;
                }
                match places.next() {
                    Some(next) => (last, count) = next,
                    None => break (list.count(), own),
                }
            };
            if start.0 > end.0 || start.1 > end.1 {
                return None;
            }
            let mut edit = ReplacedEntries { items_before: start.0..end.0, visuals_before: start.1..end.1, ..Default::default() };
            for entry in entries.by_ref().take(count - taken) {
                let visual = match entry {
                    CompositionEntry::Item(_, item) => {
                        edit.items.push(item);
                        continue;
                    }
                    CompositionEntry::Visual(visual) => visual,
                };
                let shadow = if visual.may_cast_theme_shadow() { visual.ensure_theme_shadow_composition_visual() } else { None };
                for shown in shadow.into_iter().chain([(*visual.own_composition_visual()?).clone()]) {
                    edit.visuals.push(shown);
                    edit.positions.push(edit.items.len() as u32);
                }
            }
            taken = count;
            edits.push(edit);
        }

        // What the visuals that left showed, where that is not among what was listed again.
        let mut left = Vec::with_capacity(noted.left.len() + noted.left_visuals.len());
        for (item, index) in &noted.left {
            if !list.item_at(*index).is_some_and(|listed| Rc::ptr_eq(&listed, item)) {
                return None;
            }
            let children = list.children_before(*index).min(own);
            left.push((*index..*index + 1, children..children));
        }
        for index in Self::places_of_child_visuals(visuals, &noted.left_visuals) {
            let items = list.position(index);
            left.push((items..items, index..index + 1));
        }
        if left.iter().any(|(_, visuals)| visuals.end > own) {
            return None;
        }
        left.sort_unstable_by_key(|(items, visuals)| items.start + visuals.start);
        left.dedup();
        let mut listed = std::mem::take(&mut edits).into_iter().peekable();
        for (items_before, visuals_before) in left {
            let place = items_before.start + visuals_before.start;
            while let Some(edit) = listed.next_if(|edit| edit.range().start <= place) {
                edits.push(edit);
            }
            match edits.last_mut() {
                Some(edit) if edit.range().contains(&place) => {}
                Some(edit) if edit.range().end == place && edit.is_empty() => {
                    (edit.items_before.end, edit.visuals_before.end) = (items_before.end, visuals_before.end);
                }
                _ => edits.push(ReplacedEntries { items_before, visuals_before, ..Default::default() }),
            }
        }
        edits.extend(listed);
        crate::perf_count!(CompositionChildrenListed);
        shown.replace_entries(edits);
        Some(())
    }

    /// Where those of `wanted` that are among `visuals` are.
    fn places_of_child_visuals(visuals: &CompositionVisualCollection, wanted: &[Rc<CompositionVisual>]) -> Vec<usize> {
        if let [one] = wanted {
            return visuals.index_of(one).into_iter().collect();
        }
        let wanted: FxHashSet<*const CompositionVisual> = wanted.iter().map(Rc::as_ptr).collect();
        let count = if wanted.is_empty() { 0 } else { visuals.count() };
        (0..count).filter(|index| wanted.contains(&Rc::as_ptr(&visuals.get(*index)))).collect()
    }

    /// The child visuals of `composition_visual`, that of the visual, which are shown after what is below the visual: the ones of removed children that
    /// play their implicit hide animation, the child composition visual, and the layer.
    fn other_composition_children(&self, composition_visual: &CompositionDrawListVisual) -> SmallVec<[Rc<CompositionVisual>; 2]> {
        let unloading = self.read_composition_extras(|extras| extras.unloading_visuals.clone()).unwrap_or_default();
        let others = unloading.into_iter().chain(self.child_composition_visual()).chain(self.composition_layer_visual());
        // One of them may have been moved to another compositor.
        others.filter(|other| Rc::ptr_eq(other.compositor(), composition_visual.compositor())).collect()
    }

    /// Where the `noted` children are among `children`, in their order. A child is looked for from the one before it on, and around the place it was
    /// noted with, as others came or left before it since. Together that is as many looks as there are children, and those that are not found by then
    /// are found by one more walk over all of them.
    fn places_of_noted(&self, children: &[Ref<Visual>], noted: &[(OpaqueOwnerSlot, Option<usize>)]) -> Option<Vec<usize>> {
        let mut places = Vec::with_capacity(noted.len());
        // The ones that are not found, by their addresses.
        let mut missing: Vec<usize> = Vec::new();
        let address = |child: &Ref<Visual>| std::ptr::from_ref::<Visual>(child) as usize;
        let (mut looks, mut next) = (children.len(), 0);
        for (child, near) in noted {
            // One that left again is not among them, and its items are noted.
            let is_here = |child: &Ref<Visual>| child.visual_parent().is_some_and(|parent| std::ptr::eq(&*parent, self));
            let Some(child) = child.opaque_raw().and_then(visual_from_owner_raw).filter(is_here) else {
                continue;
            };
            let from = |look: usize| match (*near, look % 3) {
                (None, _) => next + look,
                (Some(_), 0) => next + look / 3,
                (Some(near), 1) => near + look / 3,
                (Some(near), _) => near.wrapping_sub(look / 3 + 1),
            };
            let most = if near.is_some() { looks } else { looks.min(children.len() - next) };
            let found = (0..most).map(from).position(|place| children.get(place) == Some(&child));
            looks -= found.map_or(most, |look| look + 1);
            match found.map(from) {
                Some(place) => {
                    places.push(place);
                    next = place + 1;
                }
                None => missing.push(address(&child)),
            }
        }
        #[cfg(test)]
        SEARCHED_FOR_TESTS.set(SEARCHED_FOR_TESTS.get() + children.len() - looks);
        if !missing.is_empty() {
            missing.sort_unstable();
            missing.dedup();
            let found = places.len();
            places.extend((0..children.len()).filter(|place| missing.binary_search(&address(&children[*place])).is_ok()));
            #[cfg(test)]
            SEARCHED_FOR_TESTS.set(SEARCHED_FOR_TESTS.get() + children.len());
            if places.len() - found != missing.len() {
                return None;
            }
        }
        places.sort_unstable();
        places.dedup();
        Some(places)
    }

    /// The first entry that a list has for `children`; `Some(None)` where they show nothing. `None` where that is not the order of the tree, or
    /// after a look at `looks` visuals.
    fn first_shown(children: &[Ref<Visual>], looks: &mut usize) -> Option<Option<CompositionEntry>> {
        Self::shown_at_an_end(children, false, looks)
    }

    /// As [`first_shown`](Self::first_shown), the last one.
    fn last_shown(children: &[Ref<Visual>], looks: &mut usize) -> Option<Option<CompositionEntry>> {
        Self::shown_at_an_end(children, true, looks)
    }

    fn shown_at_an_end(children: &[Ref<Visual>], last: bool, looks: &mut usize) -> Option<Option<CompositionEntry>> {
        for index in 0..children.len() {
            let child = &children[if last { children.len() - 1 - index } else { index }];
            *looks = looks.checked_sub(1)?;
            if child.has_composition_visual() {
                return Some(Some(CompositionEntry::Visual(child.clone())));
            }
            let own = || {
                let item = child.composition_item().filter(|item| !item.is_departed())?;
                Some(CompositionEntry::Item(child.clone(), item))
            };
            let below = |looks: &mut usize| {
                let Some(below) = child.visual_children_snapshot().filter(|below| !below.is_empty()) else { return Some(None) };
                if child.has_non_uniform_z_index_children() {
                    return None;
                }
                Self::shown_at_an_end(&below, last, looks)
            };
            // What is below a visual is after it.
            let entry = if last {
                below(looks)?.or_else(own)
            } else {
                match own() {
                    None => below(looks)?,
                    own => own,
                }
            };
            if entry.is_some() {
                return Some(entry);
            }
        }
        Some(None)
    }

    /// Debug builds: lists what is below the composition visual of a visual that says it is
    /// listed, and fails when the lists were not the ones it had: something changed the tree
    /// below without a notice ([`forget_composition_children`](Self::forget_composition_children)).
    /// Not with the feature `perf-counters`, whose counts are those of a release build.
    #[cfg(all(debug_assertions, not(feature = "perf-counters")))]
    pub(crate) fn assert_composition_children_listed(&self) {
        let Some(composition_visual) = self.own_composition_visual() else { return };
        let shown = || {
            let children = composition_visual.children();
            let children: Vec<*const CompositionVisual> =
                (0..children.count()).map(|index| Rc::as_ptr(&children.get(index))).collect();
            let (items, positions) = composition_visual.draw_items().map_or((Vec::new(), Vec::new()), |list| {
                let items: Vec<*const CompositionDrawItem> =
                    (0..list.count()).filter_map(|index| list.item_at(index)).map(|item| Rc::as_ptr(&item)).collect();
                let positions: Vec<usize> = (0..children.len()).map(|child| list.position(child)).collect();
                (items, positions)
            });
            (children, items, positions)
        };
        let before = shown();
        #[cfg(test)]
        let listed = LISTED_FOR_TESTS.get();
        self.synchronize_composition_child_visuals();
        #[cfg(test)]
        LISTED_FOR_TESTS.set(listed);
        assert!(
            before == shown(),
            "what is below the composition visual of a visual changed without a notice to the visual"
        );
    }

    /// What is below the composition visual of this visual, in the order it is shown: for each
    /// visual child in Z order its composition visual, or, when it has none, what it drew and
    /// then what is below it (section 9.42).
    pub(crate) fn collect_composition_entries(&self, out: &mut Vec<CompositionEntry>) {
        self.for_each_shown_child(&mut |child| child.collect_composition_entry(out));
    }

    /// Calls `each` with the visual children in the order they are shown.
    fn for_each_shown_child(&self, each: &mut dyn FnMut(&Ref<Visual>)) {
        let Some(children) = self.visual_children_snapshot() else { return };
        if self.has_non_uniform_z_index_children() && children.len() > 1 {
            let mut sorted: Vec<(i32, usize)> =
                children.iter().enumerate().map(|(index, child)| (child.z_index(), index)).collect();
            // The indices keep the order of elements with the same Z index.
            sorted.sort_unstable();
            for (_, index) in sorted {
                each(&children[index]);
            }
        } else {
            children.iter().for_each(each);
        }
    }

    /// [`collect_composition_entries`](Self::collect_composition_entries) for the lists of the
    /// composition visual of this visual: the items of the visuals that clip to their bounds are
    /// told how many of the entries after theirs they clip, and one that draws nothing gets an
    /// item for its clip (section 9.115). `needed` are the visuals that clip more than an item
    /// can, or have more below them than a list is to have (section 9.129): `out` has each of them
    /// as the composition visual it is to get. Returns how many visuals were looked at.
    fn list_composition_entries(&self, out: &mut Vec<CompositionEntry>, needed: &mut Vec<Ref<Visual>>) -> usize {
        let mut visuals = 0;
        self.for_each_shown_child(&mut |child| visuals += child.list_composition_entry(out, needed));
        visuals
    }

    fn list_composition_entry(&self, out: &mut Vec<CompositionEntry>, needed: &mut Vec<Ref<Visual>>) -> usize {
        #[cfg(test)]
        LISTED_FOR_TESTS.set(LISTED_FOR_TESTS.get() + 1);
        if self.has_composition_visual() {
            out.push(CompositionEntry::Visual(self.to_ref()));
            return 1;
        }
        let item = self.composition_item.get().filter(|item| !item.is_departed());
        let at = out.len();
        if let Some(item) = &item {
            out.push(CompositionEntry::Item(self.to_ref(), item.clone()));
        }
        let first = out.len();
        let visuals = self.list_composition_entries(out, needed);
        let below = out.len() - first;

        let clips = self.composition_styled_inputs().clip_to_bounds;
        let state = self.elided_state.get();
        if (state & ELIDED_CLIPS != 0) != clips {
            self.elided_state.set(state ^ ELIDED_CLIPS);
        }
        let is_long = below != 0 && visuals > LISTED_VISUALS;
        if is_long || (clips && below != 0 && !Self::an_item_clips(&out[first..])) {
            // It is one entry of this list, and shows what is below it itself.
            needed.push(self.to_ref());
            out.truncate(at);
            out.push(CompositionEntry::Visual(self.to_ref()));
            return 1;
        }
        let visuals = visuals + 1;
        if !clips || below == 0 {
            let Some(item) = item else { return visuals };
            if item.has_data() {
                if item.holds_others() {
                    item.set_below(0);
                    self.place_composition_items_below();
                }
            } else {
                // It was there for a clip that cuts nothing any more.
                out.remove(at);
                self.release_composition_item();
            }
            return visuals;
        }
        let item = item.unwrap_or_else(|| {
            let offset = self.composition_item_offset(true);
            let item = CompositionDrawItem::new_for_visual(self, None, offset, self.composition_item_clip());
            item.set_visible(self.is_drawn());
            self.set_composition_item(Some(item.clone()));
            out.insert(at, CompositionEntry::Item(self.to_ref(), item.clone()));
            item
        });
        // One whose clip no update pass has written yet, as that of a hidden visual.
        if item.clip().is_none() {
            item.set_clip(self.composition_item_clip());
        }
        let held = item.holds_others();
        item.set_below(below as u32);
        if !held {
            self.place_composition_items_below();
        }
        visuals
    }

    /// Whether `entries` are few enough, and drawings alone, so that an item clips them (section 9.115).
    fn an_item_clips(entries: &[CompositionEntry]) -> bool {
        entries.len() <= CLIPPED_NODES as usize
            && entries.iter().all(|entry| matches!(entry, CompositionEntry::Item(..)))
    }

    fn collect_composition_entry(&self, out: &mut Vec<CompositionEntry>) {
        if self.has_composition_visual() {
            out.push(CompositionEntry::Visual(self.to_ref()));
            return;
        }
        if let Some(item) = self.composition_item.get() {
            if !item.is_departed() {
                out.push(CompositionEntry::Item(self.to_ref(), item));
            }
        }
        // Always recurse even when `is_deferred_offscreen()` is set: a container with no own
        // `composition_item` may still have previously-recorded descendant items or descendant
        // composition visuals that are already listed in the ancestor's `CHILDREN_LISTED` cache.
        self.collect_composition_entries(out);
    }

    /// Marks this visual as having skipped its dirty `render()` while not effectively visible.
    #[inline]
    pub(crate) fn mark_skipped_hidden_render(&self) {
        self.elided_state.set(self.elided_state.get() | ELIDED_SKIPPED_HIDDEN_RENDER);
    }

    #[inline]
    pub(crate) fn is_deferred_offscreen(&self) -> bool {
        self.elided_state.get() & ELIDED_DEFERRED_OFFSCREEN != 0
    }

    #[inline]
    pub(crate) fn set_deferred_offscreen(&self, deferred: bool) {
        let state = self.elided_state.get();
        self.elided_state.set(if deferred {
            state | ELIDED_DEFERRED_OFFSCREEN
        } else {
            state & !ELIDED_DEFERRED_OFFSCREEN
        });
    }

    /// Whether this elided visual lies completely outside its `ClipToBounds` composition holder's
    /// padded viewport, so its `render()` pass can be safely deferred until scroll or layout
    /// brings it near the viewport. The visuals from the holder up to the one that clips are marked then.
    pub(crate) fn is_offscreen_in_clip(
        &self,
        placements: &mut CompositionItemPlacements,
        holder_clips: &mut rustc_hash::FxHashMap<usize, ClipOfHolder>,
    ) -> bool {
        let Some(CompositionItemPlacement { holder, position: (x, y), .. }) = self.composition_item_placement(placements)
        else {
            return false;
        };
        let size = self.bounds();
        let bounds = Rect::new(x, y, size.width, size.height);
        if placements.is_seen(&holder, bounds) {
            return false;
        }
        let hkey = &*holder as *const Visual as usize;
        let clip = match holder_clips.entry(hkey) {
            std::collections::hash_map::Entry::Occupied(known) => known.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => {
                let clip = holder.clip_of_holder(placements);
                placements.seen = Some((holder.downgrade(), clip.as_ref().map_or(NO_CLIP, |(_, clip, _)| *clip)));
                entry.insert(clip)
            }
        };
        let Some((clips, clip, is_marked)) = clip else { return false };
        let is_outside = is_outside(*clip, bounds);
        if is_outside && !std::mem::replace(is_marked, true) {
            holder.mark_deferred_up_to(clips);
        }
        is_outside
    }

    /// The clip that cuts what the composition visual of this visual shows: its own, or that of the nearest composition visual above it
    /// that clips, when the ones on the way are there for the number of things below them or for their moves alone (section 9.129). What
    /// one shows that was given out may be shown elsewhere as well, whole.
    fn clip_of_holder(&self, placements: &mut CompositionItemPlacements) -> ClipOfHolder {
        let mut holder = self.to_ref();
        let (mut x, mut y) = (0.0, 0.0);
        while !holder.clip_to_bounds() {
            if holder.composition_visual_handed_out.get() || holder.sets_what_a_composition_visual_applies() {
                return None;
            }
            let CompositionItemPlacement { holder: above, position: offset, .. } =
                holder.composition_item_placement(placements)?;
            (x, y) = (x + offset.0, y + offset.1);
            holder = above;
        }
        if holder.has_render_transform.get()
            || holder.has_manipulation_transform.get()
            || holder.composition_facade_transform_matrix().is_some()
        {
            return None;
        }
        let bounds = holder.bounds();
        if bounds.width <= 0.0 || bounds.height <= 0.0 {
            return None;
        }
        let pad_x = bounds.width.max(256.0);
        let pad_y = bounds.height.max(256.0);
        Some((holder, (-pad_x - x, -pad_y - y, bounds.width + pad_x - x, bounds.height + pad_y - y), false))
    }

    /// Marks this visual, which shows others that are left out, and the ones above it up to `clips`, whose clip leaves them out, as
    /// [`mark_deferred_ancestors`](Self::mark_deferred_ancestors) does. All of them, once for a pass: they were marked before up to the
    /// clip of that time, which may have been a nearer one.
    fn mark_deferred_up_to(&self, clips: &Ref<Visual>) {
        let mut cur = Some(self.to_ref());
        while let Some(node) = cur {
            node.elided_state.set(node.elided_state.get() | ELIDED_HAS_DEFERRED);
            cur = if node.ptr_eq(clips) { None } else { node.visual_parent() };
        }
    }

    /// What decides whether the visual, or one below it, is left out changed: the next update pass looks at those again.
    #[inline]
    fn look_again_at_what_is_left_out(&self) {
        if self.elided_state.get() & (ELIDED_DEFERRED_OFFSCREEN | ELIDED_HAS_DEFERRED) != 0 {
            bump_deferred_geometry_version();
        }
    }

    /// Whether the composition visual of the visual may show what is below elsewhere than the layout put it: `clip_of_holder` finds no clip
    /// through such a visual.
    fn is_shown_otherwise(&self) -> bool {
        self.composition_visual_handed_out.get()
            || self.composition_extras.get().is_some()
            || self.has_mirror_transform.get()
            || self.has_manipulation_transform.get()
            || self.has_render_transform.get()
            || self.composition_styled_inputs().has_effect
    }

    /// The visual is shown otherwise than the layout says from here on: what is left out below it is looked at again. What the clip of the
    /// visual itself cuts stays left out, as it moves with that clip. Whether something was left out.
    fn leave_nothing_out_below(&self) -> bool {
        let state = self.elided_state.get();
        if state & ELIDED_HAS_DEFERRED == 0 || self.clip_to_bounds() {
            return false;
        }
        // Nothing is left out through it any more, until it is shown as the layout says again.
        self.elided_state.set(state & !ELIDED_HAS_DEFERRED);
        bump_deferred_geometry_version();
        true
    }

    /// The composition visual of the visual is given to something other than the synchronisation of the visual tree. That may move it by an
    /// animation or a simulation of the render thread, too, of which nothing is heard here: nothing is left out below it from here on, and
    /// what was is recorded in the next update pass.
    fn composition_visual_is_given_out(&self) {
        if !self.composition_visual_handed_out.replace(true) && self.leave_nothing_out_below() {
            if let Some(source) = self.presentation_source() {
                source.renderer().composition_visual_given_out(self);
            }
        }
    }

    /// Marks the visuals above `self` with `ELIDED_HAS_DEFERRED`, so that a change of one of them has what is left out looked at again. It
    /// ends at a marked one: the visual that shows `self` is marked, with all up to the one that clips
    /// ([`is_offscreen_in_clip`](Self::is_offscreen_in_clip)), and a mark further down was made up to a clip as well.
    pub(crate) fn mark_deferred_ancestors(&self) {
        let mut cur = self.visual_parent();
        while let Some(node) = cur {
            let state = node.elided_state.get();
            if state & ELIDED_HAS_DEFERRED != 0 {
                break;
            }
            node.elided_state.set(state | ELIDED_HAS_DEFERRED);
            cur = node.visual_parent();
        }
    }

    /// Whether the visual is left out with the one above it: that one is left out, and holds this one, so that this one is not seen before
    /// that comes near the clip. One that is elsewhere is looked at where it is.
    #[inline]
    pub(crate) fn is_left_out_with_parent(&self) -> bool {
        self.visual_parent().is_some_and(|parent| parent.is_deferred_offscreen() && parent.keeps_near(self))
    }

    /// Whether the one above the visual is left out.
    pub(crate) fn has_deferred_offscreen_parent(&self) -> bool {
        self.visual_parent().is_some_and(|parent| parent.is_deferred_offscreen())
    }

    /// Whether something below the visual was left out for itself.
    #[inline]
    pub(crate) fn has_deferred_offscreen(&self) -> bool {
        self.elided_state.get() & ELIDED_HAS_DEFERRED != 0
    }

    /// Whether `child` is seen only near the visual, which it is in or which clips it.
    fn keeps_near(&self, child: &Visual) -> bool {
        let (size, bounds) = (self.bounds().size(), child.bounds());
        let is_in = bounds.x >= -LEFT_OUT_OVERHANG
            && bounds.y >= -LEFT_OUT_OVERHANG
            && bounds.x + bounds.width <= size.width + LEFT_OUT_OVERHANG
            && bounds.y + bounds.height <= size.height + LEFT_OUT_OVERHANG;
        is_in || self.clip_to_bounds()
    }

    /// Something of the visual changed, which is left out and stays so. What the one above does not hold any more, of the visual and those
    /// directly below it, is not left out with that one from here on: it is added to `out`, with all that is left out with it.
    pub(crate) fn part_from_what_is_left_out(&self, out: &mut Vec<Ref<Visual>>) {
        if self.has_deferred_offscreen_parent() && !self.is_left_out_with_parent() {
            self.wake_deferred_subtree(out);
        } else if let Some(children) = self.visual_children_snapshot() {
            for child in children.iter().filter(|child| child.is_deferred_offscreen() && !self.keeps_near(child)) {
                child.wake_deferred_subtree(out);
            }
        }
    }

    /// Collects this visual and any descendants marked `ELIDED_DEFERRED_OFFSCREEN` for promotion.
    pub(crate) fn wake_deferred_subtree(&self, out: &mut Vec<Ref<Visual>>) {
        self.set_deferred_offscreen(false);
        out.push(self.to_ref());
        if let Some(children) = self.visual_children.get() {
            for child in children.snapshot().iter() {
                if child.is_deferred_offscreen() {
                    child.wake_deferred_subtree(out);
                }
            }
        }
    }

    /// What the visual drew, as the composition visual of the nearest visual above it that has
    /// one shows it: the visual has no composition visual of its own (section 9.42).
    #[inline]
    pub(crate) fn composition_item(&self) -> Option<Rc<CompositionDrawItem>> {
        self.composition_item.handle()
    }

    pub(crate) fn set_composition_item(&self, item: Option<Rc<CompositionDrawItem>>) {
        self.composition_item.set(item);
    }

    /// The visual draws nothing any more, or what it drew is of another compositor: the
    /// composition visual that shows the item is synchronized by the caller.
    pub(crate) fn release_composition_item(&self) {
        if let Some(item) = self.composition_item.take() {
            let held = item.holds_others();
            item.release();
            if held {
                self.place_composition_items_below();
            }
        }
    }

    /// The clip of the visual as an item.
    pub(crate) fn composition_item_clip(&self) -> Option<ItemClip> {
        self.composition_styled_inputs().clip_to_bounds.then(|| {
            let bounds = self.bounds();
            ItemClip {
                size: (bounds.width, bounds.height),
                corners: self.clip_to_bounds_radius().unwrap_or_default(),
            }
        })
    }

    /// Writes where the item of the visual is, and its clip, again.
    pub(crate) fn synchronize_composition_item(&self, placements: &mut CompositionItemPlacements) {
        if let Some(item) = self.composition_item.get() {
            item.set_offset(self.composition_item_place(placements).1);
            self.set_composition_item_clip(&item, self.composition_item_clip());
        }
    }

    /// Another clip for `item`, the item of the visual. Without one it cuts nothing, and what it cut is placed again.
    pub(crate) fn set_composition_item_clip(&self, item: &Rc<CompositionDrawItem>, clip: Option<ItemClip>) {
        let held = item.holds_others();
        item.set_clip(clip);
        if held && clip.is_none() {
            self.place_composition_items_below();
        }
    }

    /// The visual is leaving its visual tree: the renderer keeps what it drew for its return,
    /// as it keeps a composition visual (section 9.32), or the visual lets go of it. The
    /// composition visual that shows it is synchronized because its visual children changed.
    fn detach_composition_item(&self) {
        let Some(item) = self.composition_item.get() else { return };
        if item.is_departed() {
            return;
        }
        Self::note_item_left(&item);
        let kept = self
            .presentation_source
            .get()
            .is_some_and(|source| source.renderer().keep_departed_composition_item(self));
        if kept {
            item.set_departed(true);
        } else {
            self.composition_item.set(None);
            item.release();
        }
    }

    /// The composition visual that shows `item` is not to show it any more: its visual leaves its tree, or gets a composition visual.
    fn note_item_left(item: &Rc<CompositionDrawItem>) {
        if let Some(holder) = item.holder().filter(|holder| Self::is_listed_for(holder)) {
            holder.draw_items().into_iter().for_each(|list| list.note_left(item));
        }
    }

    /// What kept the item of the visual lets go of it: if the visual is still out of its tree
    /// the item is released, as it would have been when the visual left (section 9.32).
    pub(crate) fn release_departed_composition_item(&self, kept: &Rc<CompositionDrawItem>) {
        let held = self.composition_item.with(|held| held.is_some_and(|held| Rc::ptr_eq(held, kept)));
        if held && kept.is_departed() {
            self.composition_item.set(None);
            kept.release();
        }
    }

    /// The composition visual of the visual if it already has one, without creating one, marking
    /// it as handed out, or materializing its visual parent (section 9.32, 9.41).
    ///
    /// Use this for read-only inspection (such as reading compositor readback matrices) where
    /// mutating the composition tree or forcing parent materialization is undesirable. Callers
    /// that need to animate or observe parent-relative offsets should use
    /// [`composition_visual`](Self::composition_visual).
    #[inline]
    pub fn own_composition_visual(&self) -> Option<CompositionDrawListVisual> {
        if self.composition_visual_departed.get() {
            return None;
        }
        self.composition_visual.handle()
    }

    /// Whether the visual left its visual tree and its composition visual is kept for its return
    /// (section 9.32).
    #[inline]
    pub(crate) fn composition_visual_departed(&self) -> bool {
        self.composition_visual_departed.get()
    }

    /// Whether the composition visual of the visual is one that nothing but the synchronisation
    /// of the visual tree wrote to, so that it is the same as one created now once the visual is
    /// synchronized again: it was not handed out, it is a plain draw list visual, and the visual
    /// has no child composition visual and no state of the composition API. What a control adds
    /// to its composition visual is kept when the control says that it writes it whether or not
    /// it is in a tree (`ICompositionDrawListVisualExtension::follows_control_out_of_tree`).
    fn composition_visual_is_untouched(&self, composition_visual: &CompositionDrawListVisual) -> bool {
        !self.composition_visual_handed_out.get()
            && !self.child_composition_visual.is_some()
            && self.composition_extras.get().is_none()
            && composition_visual.can_be_kept_out_of_tree()
    }

    /// The visual is leaving its visual tree: asks the renderer to keep the composition visual,
    /// and reports whether it does (section 9.32). The renderer releases it in its next update
    /// pass unless the visual is back by then; inside
    /// [`leave_tree_keeping_composition_visuals`](Self::leave_tree_keeping_composition_visuals)
    /// it is kept for the caller of that instead. Whatever takes an element out of the tree and
    /// puts it back (a panel that moves a child, a virtualizing panel that recycles a row) then
    /// keeps the composition visuals of the element and of everything under it, on both sides of
    /// the compositor.
    fn keep_departed_composition_visual(&self) -> bool {
        let Some(composition_visual) = self.composition_visual.get() else { return false };
        let kept = self.composition_visual_is_untouched(&composition_visual)
            && self
                .presentation_source
                .get()
                .is_some_and(|source| source.renderer().keep_departed_composition_visual(self, &composition_visual));
        if kept {
            self.composition_visual_departed.set(true);
            bump_composition_holder_version();
            composition_visual.set_departed(true);
        }
        kept
    }

    /// What a visual does to its composition visual when it lets go of it.
    fn release_composition_visual(&self, composition_visual: &CompositionDrawListVisual) {
        if let Some(child) = self.child_composition_visual() {
            composition_visual.children().remove(&child);
        }
        if let Some(layer) = self.composition_layer_visual() {
            composition_visual.children().remove(&layer);
        }
        Self::release_orphaned_composition_visual(composition_visual);
    }

    /// Releases a composition visual whose visual is gone.
    pub(crate) fn release_orphaned_composition_visual(composition_visual: &CompositionDrawListVisual) {
        composition_visual.set_departed(false);
        composition_visual.set_draw_list(None);
        composition_visual.clear_draw_items();
        composition_visual.set_opacity_mask(None);
        // The composition visual and its children refer to each other;
        // nothing collects such a cycle here, so the visual lets go of
        // its children. They are re-added when their visuals are
        // synchronized again.
        composition_visual.children().clear();
    }

    /// What kept the composition visual of the visual lets go of it (the update pass of the
    /// renderer, or the holder of a [`KeptCompositionVisuals`]): if the visual is still out of
    /// its tree the composition visual is released, as it would have been when the visual left
    /// (section 9.32). Nothing is done when the visual is back in a tree, or holds another
    /// composition visual. A visual that left twice is released by whichever of the two lets go
    /// first: it is then created again when the visual returns, as it always was.
    pub(crate) fn release_departed_composition_visual(&self, kept: &CompositionDrawListVisual) {
        if !self.composition_visual_departed.get() {
            return;
        }
        let held = self.composition_visual.with(|held| held.is_some_and(|held| Rc::ptr_eq(held, kept)));
        if !held {
            return;
        }
        self.composition_visual_departed.set(false);
        let composition_visual = self.composition_visual.take();
        bump_composition_holder_version();
        if let Some(composition_visual) = composition_visual {
            self.release_composition_visual(&composition_visual);
        }
    }

    /// Runs `leave`, which takes this visual (or visuals in the same visual tree) out of the
    /// tree, and returns the composition visuals that were kept for what left: those of the
    /// visuals that nothing but the synchronisation of the visual tree wrote to (FerroUI
    /// addition, docs/porting/desktop-performance.md, section 9.32).
    ///
    /// They live until what is returned is released or dropped. A visual attached to a tree of
    /// the same compositor before that has the composition visual it had, with what the
    /// compositor holds for it on the render thread; one that is not lets go of it then, as it
    /// would have when it left. What recycles elements (the pool of a virtualizing panel) holds
    /// the result for as long as the element is in its pool, and nothing is kept longer than
    /// the holder decides. `None` when nothing was kept: the visual is in no tree, or its
    /// renderer keeps nothing.
    pub fn leave_tree_keeping_composition_visuals(&self, leave: impl FnOnce()) -> Option<KeptCompositionVisuals> {
        let mut leave = Some(leave);
        let mut departure = || {
            if let Some(leave) = leave.take() {
                leave();
            }
        };
        let kept = match self.presentation_source() {
            Some(source) => source.renderer().keep_composition_visuals_departing_in(&mut departure),
            None => None,
        };
        // A renderer that did not run it.
        departure();
        kept
    }

    /// The composition visual shown as the last child of the composition
    /// visual of this visual (see `ElementComposition`).
    pub fn child_composition_visual(&self) -> Option<Rc<CompositionVisual>> {
        self.child_composition_visual.handle()
    }

    pub fn set_child_composition_visual(&self, value: Option<Rc<CompositionVisual>>) {
        self.child_composition_visual.set(value);
    }

    fn with_composition_extras<R>(&self, f: impl FnOnce(&mut CompositionExtras) -> R) -> R {
        let (result, created) = {
            let created = self.composition_extras.get().is_none();
            let mut extras = self.composition_extras.get_or_init(Default::default).borrow_mut();
            (f(&mut extras), created)
        };
        if created {
            self.composition_extras_created();
        }
        result
    }

    /// The visual has state of the composition API from here on: it has a composition visual
    /// while it is in a tree (section 9.41). What set the state need not tell the renderer.
    #[cold]
    #[optimize(size)]
    fn composition_extras_created(&self) {
        if self.is_attached_to_visual_tree() && !self.has_composition_visual() {
            self.materialize_composition_visual();
        }
    }

    fn read_composition_extras<R>(&self, f: impl FnOnce(&CompositionExtras) -> R) -> Option<R> {
        self.composition_extras.get().map(|extras| f(&extras.borrow()))
    }

    /// Changes the composition extras when the visual has them. Taking something away from a
    /// visual that never had extras leaves it without them: the visuals without extras, nearly
    /// all of them, are the ones the synchronisation answers on its short paths (sections 9.28
    /// and 9.32 of docs/porting/desktop-performance.md).
    fn change_composition_extras<R>(&self, f: impl FnOnce(&mut CompositionExtras) -> R) -> Option<R> {
        self.composition_extras.get().map(|extras| f(&mut extras.borrow_mut()))
    }

    /// Whether the visual has composition extras.
    #[cfg(test)]
    pub(crate) fn has_composition_extras(&self) -> bool {
        self.composition_extras.get().is_some()
    }

    /// `UIElement.Lights`: the XAML lights the element holds. A light added
    /// to the collection is connected to the element (`OnConnected`) while
    /// the element is in a visual tree, and lights the targets of its id in
    /// the subtree of the element (winui-materials.md).
    pub fn lights(&self) -> FerroList<Ref<crate::media::XamlLight>> {
        if let Some(lights) = self.read_composition_extras(|extras| extras.lights.clone()).flatten() {
            return lights;
        }
        let lights: FerroList<Ref<crate::media::XamlLight>> = FerroList::new();
        let subscriptions = crate::media::xaml_light::track_lights(self, &lights);
        self.with_composition_extras(|extras| {
            extras.lights = Some(lights.clone());
            extras.lights_subscriptions = subscriptions;
        });
        lights
    }

    /// Whether the element holds a lights collection.
    pub fn has_lights(&self) -> bool {
        self.read_composition_extras(|extras| extras.lights.as_ref().is_some_and(|lights| lights.count() > 0))
            .unwrap_or(false)
    }

    /// The ids of the XAML lights that target the element.
    pub fn light_target_ids(&self) -> Vec<String> {
        self.read_composition_extras(|extras| extras.light_target_ids.clone()).unwrap_or_default()
    }

    /// Adds `id` to the ids of the XAML lights that target the element;
    /// returns whether it was added.
    pub(crate) fn add_light_target_id(&self, id: &str) -> bool {
        let added = self.with_composition_extras(|extras| {
            if extras.light_target_ids.iter().any(|existing| existing == id) {
                return false;
            }
            extras.light_target_ids.push(id.to_owned());
            true
        });
        if added && self.read_composition_extras(|extras| extras.light_target_subscription.is_none()).unwrap_or(true) {
            let subscription = crate::media::xaml_light::track_light_target(self);
            self.with_composition_extras(|extras| extras.light_target_subscription = Some(subscription));
        }
        added
    }

    /// Removes `id` from the ids of the XAML lights that target the element;
    /// returns whether it was there.
    pub(crate) fn remove_light_target_id(&self, id: &str) -> bool {
        self.read_composition_extras(|extras| extras.light_target_ids.iter().any(|existing| existing == id))
            .unwrap_or(false)
            && self.with_composition_extras(|extras| {
                extras.light_target_ids.retain(|existing| existing != id);
                true
            })
    }

    /// `UIElement.Translation`: the translation of the composition visual of the visual, applied
    /// after its render transform. Zero until set.
    ///
    /// As in WinUI the translation is not a styled property; setting it hands the `Translation`
    /// of the composition visual to this facade, which writes it whenever the visual is
    /// rendered again. While it was never set, the application may animate the `Translation` of
    /// the composition visual itself.
    pub fn translation(&self) -> crate::Vector3D {
        self.composition_translation().unwrap_or_default()
    }

    pub fn set_translation(&self, value: crate::Vector3D) {
        let old = self.translation();
        self.with_composition_extras(|extras| extras.translation = Some(value));
        self.invalidate_visual();
        if old != value {
            self.raise_direct_property_changed(Self::translation_property(), &old, &value);
        }
    }

    fn composition_translation(&self) -> Option<crate::Vector3D> {
        self.read_composition_extras(|extras| extras.translation).flatten()
    }

    /// Whether the composition visual of the visual is hidden by requests of the composition
    /// API (see [`add_composition_hide_request`](Self::add_composition_hide_request)).
    pub fn is_hidden_by_composition(&self) -> bool {
        self.read_composition_extras(|extras| extras.hide_requests > 0).unwrap_or(false)
    }

    /// Hides the composition visual of the visual until the matching
    /// [`remove_composition_hide_request`](Self::remove_composition_hide_request), whatever
    /// `IsVisible` says. Requests are counted. A connected animation hides its source and
    /// destination this way while it shows them through visual surfaces, which render a hidden
    /// visual (WinUI hides the element's visual with `SetConnectedAnimationRunning`).
    pub fn add_composition_hide_request(&self) {
        self.with_composition_extras(|extras| extras.hide_requests += 1);
        self.invalidate_visual();
    }

    /// Ends a request of [`add_composition_hide_request`](Self::add_composition_hide_request).
    pub fn remove_composition_hide_request(&self) {
        self.change_composition_extras(|extras| extras.hide_requests = extras.hide_requests.saturating_sub(1));
        self.invalidate_visual();
    }

    /// Whether presentation owners have suppressed this visual and its descendants in all
    /// render paths. Suppression changes no styled property, layout or logical visibility.
    /// It also applies to immediate bitmap and visual-brush captures; composition-only
    /// hiding remains independently capturable for connected animations.
    pub fn is_render_suppressed(&self) -> bool {
        self.read_composition_extras(|extras| extras.render_suppression_requests > 0)
            .unwrap_or(false)
    }

    /// Suppresses drawing until a matching remove request. Independent owners may hold
    /// requests concurrently. Input behavior is deliberately separate: editors that suppress
    /// presentation may additionally install their own temporary hit-test policy.
    pub fn add_render_suppression_request(&self) {
        let changed = self.with_composition_extras(|extras| {
            let previous = extras.render_suppression_requests;
            extras.render_suppression_requests = previous
                .checked_add(1)
                .expect("Render suppression request count exhausted");
            previous == 0
        });
        if changed {
            self.invalidate_visual();
        }
    }

    /// Releases one request without changing another owner's suppression or authored values.
    /// Removing a request when none is active is harmless.
    pub fn remove_render_suppression_request(&self) {
        if !self.is_render_suppressed() {
            return;
        }
        let changed = self.with_composition_extras(|extras| {
            extras.render_suppression_requests -= 1;
            extras.render_suppression_requests == 0
        });
        if changed {
            self.invalidate_visual();
        }
    }

    /// Whether the composition visual of the visual is kept visible by requests of the
    /// composition API although `IsVisible` is `false` (see
    /// [`add_composition_show_request`](Self::add_composition_show_request)).
    pub fn is_shown_by_composition(&self) -> bool {
        self.read_composition_extras(|extras| extras.show_requests > 0).unwrap_or(false)
    }

    /// Keeps the composition visual of the visual visible until the matching
    /// [`remove_composition_show_request`](Self::remove_composition_show_request), whatever
    /// `IsVisible` says. Requests are counted. An implicit hide animation keeps the element
    /// visible this way until it completes. A hide request wins over a show request.
    pub fn add_composition_show_request(&self) {
        self.with_composition_extras(|extras| extras.show_requests += 1);
        self.invalidate_visual();
        self.show_requests_changed();
    }

    /// Ends a request of [`add_composition_show_request`](Self::add_composition_show_request).
    pub fn remove_composition_show_request(&self) {
        let was_shown = self.is_shown_by_composition();
        self.change_composition_extras(|extras| extras.show_requests = extras.show_requests.saturating_sub(1));
        self.invalidate_visual();
        if was_shown {
            self.show_requests_changed();
        }
    }

    /// Whether the visual is drawn as far as visibility goes: it and everything it is in are
    /// visible, or are kept visible by a request of
    /// [`add_composition_show_request`](Self::add_composition_show_request). What is in an
    /// element that plays its hide animation is drawn until that completes, although none of it
    /// is effectively visible.
    pub(crate) fn is_drawn(&self) -> bool {
        self.is_effectively_visible() || self.is_kept_drawn()
    }

    /// The walk stops at the first visual that hides what it has, which is the visual itself or
    /// is near it for all but the content of an element that is hiding.
    fn is_kept_drawn(&self) -> bool {
        let mut at = Some(self.to_ref());
        while let Some(visual) = at {
            if !visual.is_visible() && !visual.is_shown_by_composition() {
                return false;
            }
            at = visual.visual_parent();
        }
        true
    }

    /// The composition API keeps the visual visible from now on, or no longer: what is in it and
    /// is drawn with it follows. A visual that is visible without that changes nothing.
    fn show_requests_changed(&self) {
        if !self.is_visible() && self.visual_parent().is_none_or(|parent| parent.is_drawn()) {
            self.update_is_drawn(self.is_shown_by_composition());
        }
    }

    fn update_is_drawn(&self, is_drawn: bool) {
        if let Some(item) = self.composition_item.get() {
            item.set_visible(is_drawn);
        }
        if self.own_composition_visual().is_some() {
            self.invalidate_composition_properties();
        }
        if is_drawn && self.elided_state.get() & ELIDED_SKIPPED_HIDDEN_RENDER != 0 {
            self.elided_state.set(self.elided_state.get() & !ELIDED_SKIPPED_HIDDEN_RENDER);
            self.invalidate_visual();
        }
        if let Some(children) = self.visual_children.get() {
            for child in children.snapshot().iter() {
                if child.is_visible() || child.is_shown_by_composition() {
                    child.update_is_drawn(is_drawn);
                }
            }
        }
    }

    /// A composition visual shown above the children of the visual and above its child
    /// composition visual (the layer of the connected animations of a top level, WinUI's
    /// `ConnectedAnimationRoot`).
    pub fn composition_layer_visual(&self) -> Option<Rc<CompositionVisual>> {
        self.read_composition_extras(|extras| extras.layer_visual.clone()).flatten()
    }

    /// Shows `visual` after the children of this visual until
    /// [`remove_composition_unloading_visual`](Self::remove_composition_unloading_visual): the
    /// image of a removed child that plays its implicit hide animation.
    pub(crate) fn add_composition_unloading_visual(&self, visual: Rc<CompositionVisual>) {
        self.with_composition_extras(|extras| extras.unloading_visuals.push(visual));
        if let Some(source) = self.presentation_source() {
            source.renderer().recalculate_children(self);
        }
    }

    /// Ends [`add_composition_unloading_visual`](Self::add_composition_unloading_visual).
    pub(crate) fn remove_composition_unloading_visual(&self, visual: &Rc<CompositionVisual>) {
        self.change_composition_extras(|extras| extras.unloading_visuals.retain(|v| !Rc::ptr_eq(v, visual)));
        if let Some(own) = self.own_composition_visual() {
            own.children().remove(visual);
        }
        if let Some(source) = self.presentation_source() {
            source.renderer().recalculate_children(self);
        }
    }

    /// Sets the visual of [`composition_layer_visual`](Self::composition_layer_visual).
    pub fn set_composition_layer_visual(&self, value: Option<Rc<CompositionVisual>>) {
        let old = self.with_composition_extras(|extras| std::mem::replace(&mut extras.layer_visual, value.clone()));
        if let (Some(old), Some(own)) = (&old, self.own_composition_visual()) {
            if !value.as_ref().is_some_and(|new| Rc::ptr_eq(new, old)) {
                own.children().remove(old);
            }
        }
        if let Some(source) = self.presentation_source() {
            source.renderer().recalculate_children(self);
        }
    }

    /// Makes sure the visual has a composition visual on `compositor` and
    /// returns it.
    pub fn attach_to_compositor(&self, compositor: &Rc<Compositor>) -> CompositionDrawListVisual {
        let had_one = self.has_composition_visual();
        let composition_visual = self.attach_to_compositor_core(compositor, None);
        self.composition_visual_is_given_out();
        if !had_one {
            // A visual in a tree that had no composition visual: its renderer places the new
            // one in the composition tree (section 9.41).
            if let Some(source) = self.presentation_source() {
                source.renderer().composition_visual_materialized(self);
            }
        }
        self.ensure_parent_composition_visual();
        composition_visual
    }

    /// [`attach_to_compositor`](Self::attach_to_compositor) for the visual tree, which hands the
    /// composition visual to nothing. `renderer` is the renderer of the tree the visual is
    /// attached to.
    pub(crate) fn attach_to_compositor_core(
        &self,
        compositor: &Rc<Compositor>,
        renderer: Option<&dyn IRenderer>,
    ) -> CompositionDrawListVisual {
        let current = self.composition_visual.get();
        if self.composition_visual_departed.replace(false) {
            // It has the composition visual it left with again, or a new one.
            bump_composition_holder_version();
            // The visual left a tree and is in one again before the renderer released its
            // composition visual (section 9.32).
            if let Some(kept) = current {
                if Rc::ptr_eq(kept.compositor(), compositor)
                    && self.composition_visual_is_untouched(&kept)
                    && renderer.is_some_and(|renderer| renderer.rejoins_departed_composition_visual(&kept))
                {
                    crate::perf_count!(CompositionVisualsKept);
                    kept.set_departed(false);
                    self.rejoin_composition_tree(&kept);
                    return kept;
                }
                self.composition_visual.take();
                self.release_composition_visual(&kept);
            }
        } else if let Some(current) = current {
            if Rc::ptr_eq(current.compositor(), compositor) {
                return current;
            }
        }
        crate::perf_count!(CompositionVisualsCreated);
        let created = self.create_composition_visual(compositor);
        if self.was_seen_without_composition_visual() {
            // What is under the visual was shown without it until now: a hit test goes on to
            // find it where it was shown, until a frame is rendered with the new one.
            created.set_shown_through();
        }
        // What the visual drew as an item of the composition visual above is the drawing of
        // its own from here on (section 9.42): the caller has that one synchronized.
        if let Some(item) = self.composition_item.take() {
            Self::note_item_left(&item);
            item.set_departed(false);
            if let Some(data) = item.take_data() {
                if data.is_of(compositor) {
                    created.set_draw_list(Some(data));
                } else {
                    data.dispose();
                }
            }
        }
        self.composition_visual.set(Some(created.clone()));
        bump_composition_holder_version();
        self.composition_visual_handed_out.set(false);
        self.composition_visual_created(&created);
        created
    }

    /// A kept composition visual is still a child of the composition visual its visual was under.
    /// When the visual is now under another one, it leaves the old one here: the old parent may
    /// be synchronized after the new one, and a composition visual has one parent.
    fn rejoin_composition_tree(&self, kept: &CompositionDrawListVisual) {
        let Some(old_parent) = kept.parent() else { return };
        // The parent of a composition visual is the one of the nearest visual above that has a
        // composition visual (section 9.41).
        let same_parent = self
            .nearest_composition_ancestor()
            .and_then(|parent| parent.own_composition_visual())
            .is_some_and(|new_parent| Rc::ptr_eq(&new_parent, &old_parent));
        if !same_parent {
            old_parent.children().take_out(kept);
        }
    }

    /// Whether any child has a non-default Z index.
    pub fn has_non_uniform_z_index_children(&self) -> bool {
        self.has_non_uniform_z_index_children.get()
    }

    /// Whether this control is attached to a visual root.
    #[inline]
    pub fn is_attached_to_visual_tree(&self) -> bool {
        self.presentation_source.is_some()
    }

    /// The control's parent visual.
    #[inline]
    pub fn visual_parent(&self) -> Option<Ref<Visual>> {
        self.visual_parent.upgrade()
    }

    /// The control's parent visual, without a handle to it.
    ///
    /// # Safety
    /// The tree holds the parent as long as nothing runs that may change it.
    #[inline]
    pub(crate) unsafe fn visual_parent_unheld(&self) -> Option<&Visual> {
        // SAFETY: nothing writes the cell while it is read; the caller answers for the rest.
        unsafe { self.visual_parent.peek()?.with_live(|parent| &*(parent as *const Visual)) }
    }

    /// The number of visuals attached to a rooted visual tree (on this
    /// thread; visuals are UI-thread-affine).
    #[cfg(test)]
    pub(crate) fn rooted_visual_children_count() -> i32 {
        ROOTED_VISUAL_CHILDREN_COUNT.with(Cell::get)
    }

    // --- methods ----------------------------------------------------------

    /// Invalidates the visual and queues a repaint.
    pub fn invalidate_visual(&self) {
        self.tell_renderer(|renderer, visual| renderer.add_dirty(visual));
    }

    /// Tells the renderer of the tree the visual is in. The presentation source is held as long as that lasts, and the renderer with it: what is told may
    /// run code of a program, which can take the visual out of its tree.
    #[inline]
    fn tell_renderer(&self, tell: impl Fn(&dyn IRenderer, &Visual)) {
        let Some(source) = self.presentation_source() else { return };
        match source.layout_and_renderer() {
            Some((_, renderer)) => tell(renderer, self),
            None => tell(&*source.renderer(), self),
        }
    }

    /// Invalidates the visual because its layout was invalidated: its drawing is recorded
    /// again, and its area is drawn again only when it draws something else than it drew. A
    /// FerroUI addition (docs/porting/desktop-performance.md, section 9.53): upstream
    /// invalidates the visual, whose area is then drawn again whatever it draws.
    #[cfg(test)]
    pub(crate) fn invalidate_visual_for_layout(&self) {
        if let Some(source) = self.presentation_source() {
            source.renderer().add_dirty_for_layout(self);
        }
    }

    /// Invalidates the composition properties of this visual (its render transform and opacity)
    /// but not its drawing: the renderer synchronizes the properties without calling `render`
    /// again. A FerroUI addition (docs/porting/desktop-performance.md, section 9.5): upstream
    /// invalidates the visual, which records its drawing again.
    pub fn invalidate_composition_properties(&self) {
        self.tell_renderer(|renderer, visual| renderer.add_dirty_properties(visual));
    }

    /// Indicates that a property change should cause `invalidate_visual` to
    /// be called on objects of class `T`.
    ///
    /// When the value of such a property is a media object that can change
    /// (a brush, pen, geometry, transform, effect or image), its
    /// invalidation invalidates the visual as well.
    pub fn affects_render<T: ObjectType + Upcast<Visual>>(properties: &[&'static FerroProperty]) {
        for property in properties {
            if can_value_affect_render(property.property_type()) {
                property
                    .changed()
                    .add_class_effect::<T>(4 | 0x80, |sender, e| {
                        let visual: &Visual = sender.upcast();
                        visual.follow_value(e.property(), e.new_value());
                        visual.invalidate_visual();
                    })
                    .detach();
            } else {
                property
                    .changed()
                    .add_class_effect::<T>(4, |sender, _| {
                        let visual: &Visual = sender.upcast();
                        visual.invalidate_visual();
                    })
                    .detach();
            }
        }
    }

    /// Moves the invalidation subscription of a render-affecting property
    /// from its old value to its new value.
    pub(crate) fn follow_value(&self, property: &'static FerroProperty, new_value: &dyn std::any::Any) {
        let old = self.change_subscriptions(|subscriptions| {
            let position = subscriptions.affects_render.iter().position(|(p, _)| *p == property);
            position.map(|position| subscriptions.affects_render.swap_remove(position))
        });
        if let Some((_, subscription)) = old.flatten() {
            subscription.end();
        }

        // The handler is made for a value that can change only: an immutable
        // brush, the common value of a brush property, has nothing to
        // subscribe to. A media object with a list of its own takes the one
        // handler of the visual, with no allocation for the value.
        if let Some((object, list, is_used)) = crate::media::invalidation_list_of_value(new_value) {
            if is_used {
                crate::media::used::use_begins(object);
            }
            let token = list.add(self.invalidate_handler());
            let subscription = RenderSubscription::Listed(object.to_weak(), token);
            self.with_subscriptions(|subscriptions| subscriptions.affects_render.push((property, subscription)));
            return;
        }
        let Some(source) = affects_render_source(new_value) else { return };
        let subscription = RenderSubscription::Disposable(source.invalidated(self.invalidate_handler()));
        self.with_subscriptions(|subscriptions| subscriptions.affects_render.push((property, subscription)));
    }

    /// Whether a visual listens to a value of a render-affecting property ([`follow_value`](Self::follow_value)): one that can change itself.
    #[cfg(feature = "language-binding")]
    pub(crate) fn is_followed(value: &dyn std::any::Any) -> bool {
        crate::media::invalidation_list_of_value(value).is_some() || affects_render_source(value).is_some()
    }

    /// The handler that invalidates the visual, made once.
    fn invalidate_handler(&self) -> Rc<dyn Fn()> {
        self.with_subscriptions(|subscriptions| {
            subscriptions
                .invalidate
                .get_or_insert_with(|| {
                    let weak = self.to_ref().downgrade();
                    Rc::new(move || {
                        if let Some(target) = weak.upgrade() {
                            target.invalidate_visual();
                        }
                    })
                })
                .clone()
        })
    }

    /// Called when a visual's render transform property changes: while the
    /// visual is attached, the subscription to the transform's `changed`
    /// notification moves from the old value to the new one.
    fn render_transform_changed(e: &FerroPropertyChangedEventArgs<'_>) {
        let Some(sender) = e.sender().downcast_ref::<Visual>() else { return };
        let (_, new_value) = e.get_old_and_new_value::<Option<Rc<dyn ITransform>>>();
        sender.has_render_transform.set(new_value.is_some());
        bump_geometry_version();

        if sender.visual_root().is_some() {

            // The old transform's subscription is the one held.
            let subscription = new_value.as_ref().and_then(|new_value| {
                let new_transform = new_value.as_any().downcast_ref::<Transform>()?;
                let weak = sender.to_ref().downgrade();
                Some(new_transform.changed(move || {
                    if let Some(visual) = weak.upgrade() {
                        visual.render_transform_value_changed();
                    }
                }))
            });
            sender.set_render_transform_subscription(subscription);

            sender.invalidate_composition_properties();
        }
    }

    /// Called when the render transform's `changed` notification is raised.
    fn render_transform_value_changed(&self) {
        bump_geometry_version();
        self.invalidate_composition_properties();
    }

    fn set_render_transform_subscription(&self, value: Option<Subscription>) {
        // Taking a subscription that is not there makes nothing.
        let previous = match value {
            Some(value) => self.with_subscriptions(|subscriptions| subscriptions.render_transform.replace(value)),
            None => self.change_subscriptions(|subscriptions| subscriptions.render_transform.take()).flatten(),
        };
        if let Some(previous) = previous {
            previous.dispose();
        }
    }

    /// Changes the subscriptions of the visual, which are made when it has none.
    fn with_subscriptions<R>(&self, change: impl FnOnce(&mut VisualSubscriptions) -> R) -> R {
        let mut subscriptions = self.subscriptions.take().unwrap_or_default();
        let result = change(&mut subscriptions);
        self.subscriptions.set(Some(subscriptions));
        result
    }

    /// Changes the subscriptions of the visual if it has any. They stay once they were made: a
    /// visual whose brush tells when it changes is given such a brush again.
    fn change_subscriptions<R>(&self, change: impl FnOnce(&mut VisualSubscriptions) -> R) -> Option<R> {
        let mut subscriptions = self.subscriptions.take()?;
        let result = change(&mut subscriptions);
        self.subscriptions.set(Some(subscriptions));
        Some(result)
    }

    /// Whether the visual keeps the events few visuals have a handler for.
    #[cfg(test)]
    pub(crate) fn has_rare_visual_events(&self) -> bool {
        self.rare_events.get().is_some()
    }

    /// Whether the visual keeps subscriptions to the values of its properties.
    #[cfg(test)]
    pub(crate) fn has_subscriptions(&self) -> bool {
        self.subscriptions.is_some()
    }

    /// Attaches or detaches the root visual of a presentation source.
    pub fn set_presentation_source_for_root_visual(&self, presentation_source: Option<Rc<dyn IPresentationSource>>) {
        let current = self.presentation_source();
        let same = match (&current, &presentation_source) {
            (Some(a), Some(b)) => Rc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }

        if let Some(current) = current {
            assert!(
                presentation_source.is_none(),
                "Visual is already attached to a presentation source. Only one presentation source can be \
                 attached to a visual tree."
            );
            let e = VisualTreeAttachmentEventArgs::new(None, current);
            self.on_detached_from_visual_tree_core(&e);
            ways_changed(&**e.presentation_source());
        }

        self.presentation_source.set(presentation_source.clone());
        bump_composition_holder_version();

        if let Some(source) = presentation_source {
            let e = VisualTreeAttachmentEventArgs::new(None, source);
            self.on_attached_to_visual_tree_core(&e);
        }
    }

    /// The visual and those below it that have the source `before` get another one, which shows them where they are, with the same renderer: they are
    /// attached to nothing else, and only what lays them out is another (`layout/own_layout.rs`).
    #[cfg(feature = "language-binding")]
    pub(crate) fn change_source(&self, before: &Rc<dyn IPresentationSource>, source: &Rc<dyn IPresentationSource>) {
        let element = self.downcast_ref::<crate::layout::Layoutable>();
        if let Some(element) = element {
            element.leave_layout_manager();
        }
        self.presentation_source.set(Some(source.clone()));
        if let Some(element) = element {
            element.join_layout_manager();
        }
        if let Some(children) = self.visual_children.get() {
            for child in children.snapshot().iter() {
                if child.presentation_source().is_some_and(|known| Rc::ptr_eq(&known, before)) {
                    child.change_source(before, source);
                }
            }
        }
    }

    fn update_is_effectively_visible(&self, parent_state: bool) {
        let is_effectively_visible = parent_state && self.is_visible();
        if self.is_effectively_visible.get() == is_effectively_visible {
            return;
        }
        self.is_effectively_visible.set(is_effectively_visible);
        if let Some(item) = self.composition_item.get() {
            item.set_visible(is_effectively_visible);
        }
        if self.own_composition_visual().is_some() {
            self.invalidate_composition_properties();
        }
        if is_effectively_visible && (self.elided_state.get() & ELIDED_SKIPPED_HIDDEN_RENDER != 0) {
            self.elided_state.set(self.elided_state.get() & !ELIDED_SKIPPED_HIDDEN_RENDER);
            self.invalidate_visual();
        }
        if let Some(events) = self.rare_events.get().filter(|events| !events.is_effectively_visible_changed.is_empty())
        {
            for (_, handler) in events.is_effectively_visible_changed.snapshot().iter() {
                handler();
            }
        }
        // PERF-SENSITIVE: this is called on the entire hierarchy.
        if let Some(children) = self.visual_children.get() {
            for child in children.snapshot().iter() {
                child.update_is_effectively_visible(is_effectively_visible);
            }
        }
    }

    fn set_visual_parent(&self, value: Option<&Ref<Visual>>) {
        let old = self.visual_parent();
        if old.as_ref() == value {
            return;
        }
        self.visual_parent.set(value.map(Ref::downgrade));
        #[cfg(feature = "language-binding")]
        crate::language_binding::moved(self);
        if let Some(parent) = value.filter(|_| self.may_hear_resources()) {
            parent.hear_resources();
        }
        bump_geometry_version();

        if let (Some(source), Some(old)) = (self.presentation_source(), &old) {
            let e = VisualTreeAttachmentEventArgs::new(Some(old.clone()), source);
            self.on_detached_from_visual_tree_core(&e);
            ways_changed(&**e.presentation_source());
            // A parent without a composition visual does not show its children itself: the
            // visual above it that does is told that one left (section 9.41).
            if old.is_attached_to_visual_tree() {
                e.presentation_source().renderer().children_reordered(old);
            }
        }

        if let Some(parent) = value {
            if let Some(source) = parent.presentation_source() {
                let e = VisualTreeAttachmentEventArgs::new(Some(parent.clone()), source);
                self.on_attached_to_visual_tree_core(&e);
            }
        }

        self.on_visual_parent_changed(old.as_ref(), value);
    }

    fn visual_children_changed(&self, e: &NotifyCollectionChangedEventArgs<'_, Ref<Visual>>) {
        if e.action == NotifyCollectionChangedAction::Move && self.reorder_composition_items(e) {
            return;
        }
        match e.action {
            NotifyCollectionChangedAction::Add => {
                let this = self.to_ref();
                for visual in e.new_items {
                    visual.set_visual_parent(Some(&this));
                }
                self.note_new_children(e);
            }
            NotifyCollectionChangedAction::Remove => {
                for visual in e.old_items {
                    visual.set_visual_parent(None);
                }
                self.note_shown_again();
            }
            NotifyCollectionChangedAction::Replace => {
                for visual in e.old_items {
                    visual.set_visual_parent(None);
                }
                let this = self.to_ref();
                for visual in e.new_items {
                    visual.set_visual_parent(Some(&this));
                }
                self.note_new_children(e);
            }
            NotifyCollectionChangedAction::Move | NotifyCollectionChangedAction::Reset => {
                // The order of the children is the order of what shows them: a visual without
                // a composition visual has the one above it that has one told (section 9.41).
                self.forget_composition_children();
                if let Some(source) = self.presentation_source() {
                    source.renderer().recalculate_children(self);
                }
            }
        }
    }
}
