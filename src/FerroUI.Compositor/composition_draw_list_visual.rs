use super::composition_draw_item::{CompositionDrawItem, DrawItemList, ReplacedEntries};
use super::drawing::CompositionRenderData;
use super::generated::{
    CompositionContainerVisualProps, CompositionExperimentalAcrylicVisualHooks,
    CompositionExperimentalAcrylicVisualProps,
};
use super::opaque_owner::OpaqueOwnerSlot;
use super::server::{
    IServerVisualContent, ServerCompositionDrawListVisual, ServerCompositionExperimentalAcrylicVisual, DRAW_LIST_ITEMS,
    DRAW_LIST_NEW, DRAW_LIST_REDRAWN,
};
use super::transport::{BatchStreamWriter, IRegisterForSerialization};
use super::visual::CompositionVisualKind;
use super::{AdornedPlace, CompositionVisual, Compositor};
use crate::media::IntersectionResult;
use crate::platform::IHitTestGeometry;
use crate::utilities::OptionCell;
use crate::Point;
use std::cell::{Cell, OnceCell};
use std::ops::Deref;
use std::rc::Rc;

/// What a class derived from the draw list visual outside of this module
/// (the custom composition visual of a control) adds to its UI-thread side:
/// the serialization of its own changes.
pub trait ICompositionDrawListVisualExtension: 'static {
    /// `SerializeChangesCore` of the derived class: called after the draw
    /// list visual has written its own changes. What is written here is read
    /// by the server content of the visual, after the changes of the draw
    /// list visual.
    fn serialize_changes_core(&self, writer: &mut BatchStreamWriter<'_>);

    /// The extension as [`Any`](std::any::Any), for a control that reaches it through the visual
    /// instead of keeping a field for it.
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        None
    }

    /// Whether the control writes what this adds whether or not the control is in a visual tree,
    /// so that the composition visual of a control that left its tree and is back before the next
    /// update pass of the renderer is the same as one created then, and is kept (an addition,
    /// docs/porting/desktop-performance.md, section 9.32). `false` by default: the composition
    /// visual is released when its control leaves the tree, as upstream.
    fn follows_control_out_of_tree(&self) -> bool {
        false
    }

    /// Whether the visual shows the drawings of the visuals below its own that have no
    /// composition visual (the drawing items, docs/porting/desktop-performance.md, section
    /// 9.42): its server content hands out the items of the draw list visual it wraps
    /// (`IServerVisualContent::draw_items`). `false` by default: each of those visuals gets a
    /// composition visual of its own.
    fn holds_drawing_items(&self) -> bool {
        false
    }
}

/// What a draw list visual adds to a visual: its 8-byte opaque owner slot,
/// and what it drew.
pub(crate) struct DrawListData {
    props: CompositionContainerVisualProps,
    /// 8-byte owner slot: empty (standalone), 63-bit client tag, or opaque UI
    /// visual weak handle managed via registered `OpaqueOwnerHooks`.
    owner: OpaqueOwnerSlot,
    draw_list_changed: Cell<bool>,
    /// The drawing is the same but what it shows changed (section 9.14): the server redraws it.
    content_invalidated: Cell<bool>,
    draw_list: OptionCell<Rc<CompositionRenderData>>,
    /// The drawings of the visuals below that have no composition visual (section 9.42): made
    /// when the first one is listed.
    items: OnceCell<Box<DrawItemList>>,
    /// The visual left its visual tree and this composition visual is kept for its return
    /// (section 9.32). Until then it is hit tested as a released one is: it
    /// has no drawing and no children.
    departed: Cell<bool>,
    /// The visual was shown without a composition visual before this one was created
    /// (section 9.41): what is under it was drawn by the composition visual above, and the
    /// readback of what is under it says so until the first frame with this one.
    shown_through: Cell<bool>,
    /// The visual is an adorner that follows another one of the tree ([`Adorners`](super::Adorners)).
    follows: Cell<bool>,
    /// The properties of the acrylic visual, when the visual is one.
    pub(super) acrylic: Option<CompositionExperimentalAcrylicVisualProps>,
    /// The part of a derived class defined outside of this module.
    extension: Option<Rc<dyn ICompositionDrawListVisualExtension>>,
}

impl DrawListData {
    pub(super) fn props(&self) -> &CompositionContainerVisualProps {
        &self.props
    }

    pub(super) fn initialize_defaults(&self, host: &CompositionVisual) {
        self.props.initialize_defaults(host);
        if let Some(acrylic) = &self.acrylic {
            acrylic.initialize_own_defaults(host);
        }
    }

    fn serialize_draw_list(&self, host: &CompositionVisual, writer: &mut BatchStreamWriter<'_>) {
        // The drawing: unchanged, a new one, or the same one drawn again (section 9.14). And
        // whether the changes of the items follow (section 9.42).
        let items = self.items.get().filter(|items| items.has_changes());
        let items_bit = if items.is_some() { DRAW_LIST_ITEMS } else { 0 };
        if self.draw_list_changed.get() {
            writer.write(DRAW_LIST_NEW | items_bit);
            writer.write_server_object(self.draw_list.get().map(|draw_list| draw_list.server()));
            self.draw_list_changed.set(false);
        } else if self.content_invalidated.get() {
            writer.write(DRAW_LIST_REDRAWN | items_bit);
        } else {
            writer.write(items_bit);
        }
        self.content_invalidated.set(false);
        if let Some(items) = items {
            items.serialize(host, writer);
        }
        self.props.serialize_changes_core(host, writer);
    }

    pub(super) fn serialize_changes_core(&self, host: &CompositionVisual, writer: &mut BatchStreamWriter<'_>) {
        match &self.acrylic {
            // The acrylic properties follow those of the draw list visual,
            // which the generated code writes through the base hook.
            Some(acrylic) => acrylic.serialize_changes_core(host, writer),
            None => {
                self.serialize_draw_list(host, writer);
                if let Some(extension) = &self.extension {
                    extension.serialize_changes_core(writer);
                }
            }
        }
    }

    /// The drawing the visual is hit tested with: none while its visual is out of the tree.
    fn hit_test_draw_list(&self) -> Option<Rc<CompositionRenderData>> {
        if self.departed.get() {
            return None;
        }
        self.draw_list.get()
    }

    pub(super) fn is_departed(&self) -> bool {
        self.departed.get()
    }

    pub(super) fn adorner_that_follows(&self) -> Option<&OpaqueOwnerSlot> {
        if self.follows.get() { Some(&self.owner) } else { None }
    }

    pub(super) fn is_shown_through(&self) -> bool {
        self.shown_through.get()
    }

    pub(super) fn hit_test(&self, pt: Point) -> bool {
        let custom = self.owner.custom_hit_test(pt);
        let draw_list = self.hit_test_draw_list();
        if draw_list.is_none() && custom.is_none() {
            return false;
        }
        if let Some(custom) = custom {
            return custom;
        }
        draw_list.is_some_and(|draw_list| draw_list.hit_test(pt))
    }

    pub(super) fn hit_test_geometry(&self, geometry: &dyn IHitTestGeometry) -> IntersectionResult {
        let custom = self.owner.custom_hit_test_geometry(geometry);
        let draw_list = self.hit_test_draw_list();
        if draw_list.is_none() && custom.is_none() {
            return IntersectionResult::Empty;
        }
        if let Some(custom) = custom {
            return custom;
        }
        draw_list.map_or(IntersectionResult::Empty, |draw_list| draw_list.hit_test_geometry(geometry))
    }
}

impl CompositionVisual {
    /// The items the visual shows (section 9.42), if it ever had one.
    pub fn draw_items(&self) -> Option<&DrawItemList> {
        match &self.kind {
            CompositionVisualKind::DrawList(data) => data.items.get().map(|items| &**items),
            _ => None,
        }
    }

    /// The 8-byte opaque owner slot of this visual when it is a draw list visual.
    #[inline]
    pub fn draw_list_owner(&self) -> Option<&OpaqueOwnerSlot> {
        match &self.kind {
            CompositionVisualKind::DrawList(data) => Some(&data.owner),
            _ => None,
        }
    }
}

impl CompositionExperimentalAcrylicVisualHooks for CompositionVisual {
    fn base_serialize_changes_core(&self, writer: &mut BatchStreamWriter<'_>) {
        if let CompositionVisualKind::DrawList(data) = &self.kind {
            data.serialize_draw_list(self, writer);
        }
    }
}

/// A composition visual backed by a recorded [`CompositionRenderData`] draw list.
#[derive(Clone)]
pub struct CompositionDrawListVisual(Rc<CompositionVisual>);

impl Deref for CompositionDrawListVisual {
    type Target = Rc<CompositionVisual>;

    #[inline]
    fn deref(&self) -> &Rc<CompositionVisual> {
        &self.0
    }
}

impl CompositionDrawListVisual {
    /// Creates a standalone draw list visual with no UI visual owner.
    pub fn new_standalone(compositor: &Rc<Compositor>) -> CompositionDrawListVisual {
        Self::new_with_owner(compositor, OpaqueOwnerSlot::empty())
    }

    /// Creates a standalone draw list visual tagged with a 63-bit client ID.
    pub fn new_with_tag(compositor: &Rc<Compositor>, tag: u64) -> CompositionDrawListVisual {
        Self::new_with_owner(compositor, OpaqueOwnerSlot::from_client_tag(tag))
    }

    /// Creates a draw list visual with an explicit [`OpaqueOwnerSlot`].
    pub fn new_with_owner(compositor: &Rc<Compositor>, owner: OpaqueOwnerSlot) -> CompositionDrawListVisual {
        Self::create_core(compositor, owner, false, None, || Box::new(ServerCompositionDrawListVisual::new()))
    }

    /// Creates an acrylic-capable draw list visual with an explicit [`OpaqueOwnerSlot`].
    pub fn new_acrylic_with_owner(compositor: &Rc<Compositor>, owner: OpaqueOwnerSlot) -> CompositionDrawListVisual {
        Self::create_core(compositor, owner, true, None, || {
            Box::new(ServerCompositionExperimentalAcrylicVisual::new())
        })
    }

    /// The extension of the visual, if it has one.
    pub fn extension(&self) -> Option<&Rc<dyn ICompositionDrawListVisualExtension>> {
        self.data().extension.as_ref()
    }

    /// Creates a draw list visual for a derived class with custom server content
    /// and change serialization.
    pub fn with_extension_owner(
        compositor: &Rc<Compositor>,
        owner: OpaqueOwnerSlot,
        server_content: impl FnOnce() -> Box<dyn IServerVisualContent> + Send + 'static,
        extension: Rc<dyn ICompositionDrawListVisualExtension>,
    ) -> CompositionDrawListVisual {
        Self::create_core(compositor, owner, false, Some(extension), server_content)
    }

    /// Standalone constructor used by benchmarks (`composition::testing`).
    #[cfg(any(test, feature = "testing"))]
    pub fn without_visual(compositor: &Rc<Compositor>) -> CompositionDrawListVisual {
        Self::new_standalone(compositor)
    }

    fn create_core(
        compositor: &Rc<Compositor>,
        owner: OpaqueOwnerSlot,
        acrylic: bool,
        extension: Option<Rc<dyn ICompositionDrawListVisualExtension>>,
        server_content: impl FnOnce() -> Box<dyn IServerVisualContent> + Send + 'static,
    ) -> CompositionDrawListVisual {
        let has_custom_hit_test = owner.has_custom_hit_test();
        let data = DrawListData {
            props: CompositionContainerVisualProps::new(),
            owner,
            draw_list_changed: Cell::new(false),
            content_invalidated: Cell::new(false),
            draw_list: OptionCell::new(),
            items: OnceCell::new(),
            departed: Cell::new(false),
            shown_through: Cell::new(false),
            follows: Cell::new(false),
            acrylic: acrylic.then(CompositionExperimentalAcrylicVisualProps::new),
            extension,
        };
        let result = CompositionVisual::create(compositor, CompositionVisualKind::DrawList(data), server_content);
        // A visual with a custom hit test decides for itself whether it is
        // hit, whatever its bounds are.
        result.custom_hit_test_count_in_sub_tree.set(i32::from(has_custom_hit_test));
        CompositionDrawListVisual(result)
    }

    /// The handle of `visual` as a draw list visual, if it is one.
    pub fn from_visual(visual: &Rc<CompositionVisual>) -> Option<CompositionDrawListVisual> {
        matches!(visual.kind, CompositionVisualKind::DrawList(_)).then(|| CompositionDrawListVisual(visual.clone()))
    }

    /// Unwraps the underlying `Rc<CompositionVisual>`.
    #[inline]
    pub fn into_visual(self) -> Rc<CompositionVisual> {
        self.0
    }

    fn data(&self) -> &DrawListData {
        match &self.0.kind {
            CompositionVisualKind::DrawList(data) => data,
            _ => unreachable!("a draw list visual handle wraps a draw list visual"),
        }
    }

    /// The 8-byte opaque owner slot of this draw list visual.
    #[inline]
    pub fn owner(&self) -> &OpaqueOwnerSlot {
        &self.data().owner
    }

    /// The 63-bit standalone client tag, if created via [`new_with_tag`](Self::new_with_tag).
    #[inline]
    pub fn client_tag(&self) -> Option<u64> {
        self.data().owner.client_tag()
    }

    /// The raw even non-zero opaque owner handle, if created with an upper-layer owner.
    #[inline]
    pub fn opaque_owner_raw(&self) -> Option<u64> {
        self.data().owner.opaque_raw()
    }

    /// Whether the visual can be kept while its visual is out of the tree for a moment (section
    /// 9.32): nothing but the synchronisation of the visual tree writes to a plain draw list
    /// visual, and a derived one says so itself.
    pub fn can_be_kept_out_of_tree(&self) -> bool {
        let data = self.data();
        data.acrylic.is_none()
            && data.extension.as_ref().is_none_or(|extension| extension.follows_control_out_of_tree())
    }

    /// Whether the visual shows the drawings of the visuals below its own that have no
    /// composition visual (section 9.42): a plain draw list visual does, and a derived one says
    /// so itself.
    pub fn holds_drawing_items(&self) -> bool {
        let data = self.data();
        data.acrylic.is_none() && data.extension.as_ref().is_none_or(|extension| extension.holds_drawing_items())
    }

    /// Makes `items` the drawings the visual shows for the visuals below its own that have no
    /// composition visual, in paint order, and `positions` the number of them that are painted
    /// before each of its child visuals.
    pub fn set_draw_items(&self, items: Vec<Rc<CompositionDrawItem>>, mut positions: Vec<u32>) {
        let data = self.data();
        if items.is_empty() {
            if data.items.get().is_none() {
                return;
            }
            positions.clear();
        }
        let list = self.draw_items_or_empty();
        if list.set(&self.0, items, positions) {
            self.0.register_for_serialization();
        }
    }

    /// The items the visual shows: a list without any where it never had one.
    pub fn draw_items_or_empty(&self) -> &DrawItemList {
        self.data().items.get_or_init(Default::default)
    }

    /// Shows other drawings and other child visuals in ranges of what [`set_draw_items`](Self::set_draw_items) and the list of its children have, and the rest
    /// of it as it is.
    pub fn replace_entries(&self, mut edits: Vec<ReplacedEntries>) {
        if self.draw_items().is_some_and(|list| list.set_ranges(&self.0, &mut edits)) {
            self.0.register_for_serialization();
        }
        edits.retain(|edit| !edit.visuals_before.is_empty() || !edit.visuals.is_empty());
        let children: Vec<_> = edits.into_iter().map(|edit| (edit.visuals_before, edit.visuals)).collect();
        self.0.children().replace_ranges(children, usize::MAX);
    }

    /// Has the drawings the visual shows for some neighbours of the visual tree in the order of `items`, which are all of theirs. `false` where
    /// they are not together in the list, or are shown with child visuals between them: it is made anew then.
    pub fn reorder_draw_items(&self, items: &[Rc<CompositionDrawItem>]) -> bool {
        let is_done = items.is_empty() || self.draw_items().is_some_and(|list| list.reorder(&self.0, items));
        if is_done && !items.is_empty() {
            self.0.register_for_serialization();
        }
        is_done
    }

    /// The visual shows no drawing but its own.
    pub fn clear_draw_items(&self) {
        self.set_draw_items(Vec::new(), Vec::new());
    }

    /// Marks the visual as kept for a visual that left its tree, or as in use again.
    pub fn set_departed(&self, departed: bool) {
        self.data().departed.set(departed);
    }

    /// Whether the visual is an adorner that follows another one of the tree.
    #[doc(hidden)]
    pub fn follows(&self) -> bool {
        self.data().follows.get()
    }

    #[doc(hidden)]
    pub fn set_follows(&self, value: bool) {
        self.data().follows.set(value);
    }

    /// Whether the render thread was told where to show the visual.
    #[doc(hidden)]
    pub fn is_shown_over_another(&self) -> bool {
        self.visual_props().adorned_visual().is_some()
    }

    /// What the visual follows is in no tree.
    #[doc(hidden)]
    pub fn show_nowhere(&self) {
        self.visual_props().set_adorned_place(&***self, AdornedPlace::Nowhere);
    }

    /// Marks the visual as created for a visual that was shown without a composition visual
    /// until now (section 9.41): hit tests pass through it until it has a readback.
    pub fn set_shown_through(&self) {
        self.data().shown_through.set(true);
    }

    pub fn draw_list(&self) -> Option<Rc<CompositionRenderData>> {
        self.data().draw_list.get()
    }

    /// Keeps the drawing but has the server draw it again: the visual was invalidated and
    /// recorded the drawing it has, while something it draws through (a mask, an effect, a
    /// brush) may have changed (an addition, desktop-performance.md section 9.14).
    pub fn invalidate_draw_list_content(&self) {
        let data = self.data();
        if !data.draw_list.is_some() {
            return;
        }
        data.content_invalidated.set(true);
        self.0.register_for_serialization();
    }

    pub fn set_draw_list(&self, value: Option<Rc<CompositionRenderData>>) {
        let data = self.data();
        // Nothing to do
        if value.is_none() && !data.draw_list.is_some() {
            return;
        }

        let old = data.draw_list.replace(value);
        if let Some(old) = old {
            old.dispose();
        }
        data.draw_list_changed.set(true);
        self.0.register_for_serialization();
    }
}
