//! The managed half of an element: what lets a .NET class derive from any FerroUI control.
//!
//! The element stays the FerroUI control it is. Where its .NET class overrides a member of the layout,
//! of the drawing, of the template or of the items, the element gets a copy of the virtual table of its
//! class in which that slot calls .NET ([`ferro_avalonia_managed_attach`]). A `base.` call of the .NET
//! override runs the slot of the original table ([`ferro_avalonia_base_measure`] and its neighbours).
//! There is one layout, the one of `ferroui-base`: .NET asks it to measure and to arrange, and reads
//! the sizes it found.
//!
//! The .NET object owns its element (it holds a handle of it) and the element knows the object by the
//! weak `GCHandle` given here, so that neither keeps the other alive. The peer is forgotten when .NET
//! releases the handle ([`forget`]); an element that outlives its object behaves as its class does.

pub use crate::managed_calls::*;
use crate::custom_draw::run_managed_render;
use crate::managed_gestures::{GestureTable, ManagedRecognizer};
use crate::managed_range::ManagedRange;
use crate::records::{give_first_record, give_record, hold, numbered, record_of, take_from, Record};
use ferroui_base::collections::FerroList;
use ferroui_base::controls::{NameScope, NameScopeRef};
use ferroui_base::input::gesture_recognizers::GestureRecognizer;
use ferroui_base::input::InputElement;
use ferroui_base::layout::{Layoutable, MeasureHold};
use ferroui_base::media::{DrawingContext, Geometry};
use ferroui_base::reactive::Subscription;
use ferroui_base::styling::ITemplate;
use ferroui_base::{BoxedValue, ChangeHandlerLayer, FerroObject, FerroObjectVTable, InheritedReaction, InheritedReactions, Matrix, ObjectType, Rect, Ref, Size, StyledElement, TypeIdentity, TypeInfo, Upcast, Visual, WeakRef};
use ferroui_capi::{
    handle_of, object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_NOT_FOUND, FERRO_INVALID_ARGUMENT,
    FERRO_NULL_POINTER, FERRO_OK, FERRO_TYPE_MISMATCH,
};
use ferroui_controls::generators::RecycleKey;
use ferroui_controls::shapes::{Path, Shape};
use ferroui_controls::presenters::{ContentPresenter, ItemsPresenter, ScrollContentPresenter};
use ferroui_controls::primitives::{Popup, PopupFlyoutBase, RangeBase, SelectingItemsControl, TemplateAppliedEventArgs, TemplatedControl};
use ferroui_controls::templates::{IControlTemplate, IDataTemplate, ITemplateOf, ITemplateWithParam, TemplateResult};
use ferroui_controls::{AutoCompleteBox, ComboBox, Control, Flyout, ItemsControl, ItemsSource, Panel, ScrollViewer, TabControl, TopLevel, TreeViewItem, VirtualizingPanel, Window, WindowBaseImpl};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicUsize, Ordering};

type VisualTable = <Visual as ObjectType>::VTable;
type LayoutTable = <Layoutable as ObjectType>::VTable;
type TemplatedTable = <TemplatedControl as ObjectType>::VTable;
type ItemsTable = <ItemsControl as ObjectType>::VTable;
pub(crate) type InputTable = <InputElement as ObjectType>::VTable;

/// The .NET object of an element.
#[derive(Clone, Copy)]
struct Peer {
    data: *mut c_void,
    hooks: u32,
    /// The events of the input the object has handlers for (`managed_input`).
    interest: u32,
    /// The address of the child a .NET template built, 0 for none.
    template_child: usize,
    /// FerroUI tells .NET what happens to the element.
    is_known: bool,
}

impl Peer {
    #[inline]
    fn of(record: &Record) -> Self {
        Self {
            data: record.data.get(),
            hooks: record.hooks(),
            interest: record.interest.get(),
            template_child: record.template_child.get(),
            is_known: record.is_known.get(),
        }
    }
}

/// A copy of the virtual table of a class with the slots of `hooks` replaced: the table follows the
/// address of the one it was copied from.
#[repr(C)]
struct PatchedHead {
    magic: usize,
    original: *const FerroObjectVTable,
    /// The class of .NET of the object, null for an object of a class of FerroUI.
    class: *const ManagedClass,
}

const MAGIC: usize = 0x4645_5252_4f4d_4754;

#[derive(Default)]
struct Subscriptions {
    viewport: Option<Subscription>,
    layout_updated: Option<Subscription>,
}

/// A hasher for the addresses of objects and tables: they are distinct and aligned already.
#[derive(Default, Clone, Copy)]
pub(crate) struct AddressHasher(u64);

impl std::hash::Hasher for AddressHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 = self.0.rotate_left(8) ^ u64::from(*byte);
        }
    }
    fn write_usize(&mut self, value: usize) {
        self.0 = (value as u64 >> 4).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
}

pub(crate) type Addresses<T> = HashMap<usize, T, std::hash::BuildHasherDefault<AddressHasher>>;

ferroui_base::ferro_thread_local! {
    static CALLBACKS: Cell<Option<&'static ManagedCallbacks>> = const { Cell::new(None) };
    static SUBSCRIPTIONS: RefCell<Addresses<Subscriptions>> = RefCell::new(Addresses::default());
    /// The handlers that tell the changes of an object FerroUI made, as long as .NET has one for it.
    static TOLD: RefCell<Addresses<u64>> = RefCell::new(Addresses::default());
    static TABLES: RefCell<HashMap<(usize, usize, u32), &'static PatchedHead>> = RefCell::new(HashMap::new());
    /// The name scopes of the templates being built, the innermost last.
    static SCOPES: RefCell<Vec<NameScopeRef>> = const { RefCell::new(Vec::new()) };
    /// The templates of .NET that are alive.
    static TEMPLATES: Cell<usize> = const { Cell::new(0) };
}

#[inline]
pub(crate) fn address_of(object: &FerroObject) -> usize {
    object as *const FerroObject as usize
}

/// The object of a handle, as its root class.
#[inline]
fn root<T: ObjectType + Upcast<FerroObject>>(object: &Ref<T>) -> &FerroObject {
    (**object).upcast()
}

#[inline]
fn peer_of(object: &FerroObject) -> Option<Peer> {
    record_of(object).map(Peer::of)
}

/// Is there as long as a leaf runs ([`leaf`]).
pub(crate) struct Leaf;

#[cfg(test)]
thread_local! {
    static LEAVES: Cell<usize> = const { Cell::new(0) };
}

#[cfg(test)]
impl Drop for Leaf {
    fn drop(&mut self) {
        LEAVES.with(|running| running.set(running.get() - 1));
    }
}

/// A leaf runs: a function that reads, calls nobody and waits for nobody, so that .NET calls it without telling its collector. The generator
/// of the imports knows a leaf by this call at its start, and a test ends where one gets at the functions of .NET.
#[inline(always)]
pub(crate) fn leaf() -> Leaf {
    #[cfg(test)]
    LEAVES.with(|running| running.set(running.get() + 1));
    Leaf
}

#[inline]
pub(crate) fn callbacks() -> Option<&'static ManagedCallbacks> {
    #[cfg(test)]
    LEAVES.with(|running| assert_eq!(running.get(), 0, "a function .NET calls as a leaf calls .NET"));
    CALLBACKS.with(Cell::get)
}

/// The .NET object of an object and the functions of .NET, for what calls it.
#[inline]
pub(crate) fn managed_of(object: &FerroObject) -> Option<(*mut c_void, &'static ManagedCallbacks)> {
    managed(object).map(|(peer, calls)| (peer.data, calls))
}

/// The peer and the callbacks, for a slot that calls .NET.
#[inline]
fn managed(object: &FerroObject) -> Option<(Peer, &'static ManagedCallbacks)> {
    debug_assert!(!crate::store::is_waiting(), "a change waits, and .NET is told another one before it");
    Some((peer_of(object)?, callbacks()?))
}

/// The table the class of the object gave it, behind a patched one or its own.
#[inline]
pub(crate) fn original_table<T: ObjectType + Upcast<FerroObject>>(this: &T) -> &'static T::VTable {
    let table = FerroObject::vtable_of::<T>(this) as *const T::VTable;
    // SAFETY: only an object this module attached a table to reaches this function (the slots below and
    // the calls of `base.`, which check it); its table follows a `PatchedHead`.
    let head = unsafe { &*(table as *const PatchedHead).sub(1) };
    debug_assert_eq!(head.magic, MAGIC);
    // SAFETY: the table is a copy of `original`, the table of the most-derived class of the object.
    unsafe { &*(head.original as *const T::VTable) }
}

/// The table of the FerroUI class of an element, for the calls of `base.`.
pub(crate) fn original<T: ObjectType + Upcast<FerroObject>>(this: &T) -> &'static T::VTable {
    if is_patched(this.upcast()) { original_table(this) } else { FerroObject::vtable_of(this) }
}

pub(crate) fn peer_data(object: &FerroObject) -> Option<*mut c_void> {
    peer_of(object).map(|peer| peer.data)
}

pub(crate) fn interest_of(object: &FerroObject) -> u32 {
    peer_of(object).map_or(0, |peer| peer.interest)
}

/// Changes which events an element has handlers of .NET for.
pub(crate) fn change_interest(object: &FerroObject, change: impl FnOnce(u32) -> u32) {
    if let Some(record) = record_of(object) {
        record.interest.set(change(record.interest.get()));
    }
}

/// Whether the table of an object is one this module made. Its address says so: the table stays when .NET lets go of the object, whose
/// record says nothing then.
fn is_patched(object: &FerroObject) -> bool {
    let table = FerroObject::vtable_of::<FerroObject>(object) as *const FerroObjectVTable as usize;
    REGIONS.iter().map(|region| region.load(Ordering::Relaxed)).take_while(|start| *start != 0).any(|start| table.wrapping_sub(start) < REGION)
}

/// The tables lie in regions of their own that are never given back: where each starts, 0 for none.
static REGIONS: [AtomicUsize; 64] = [const { AtomicUsize::new(0) }; 64];
const REGION: usize = 1 << 20;

/// Room for a table and its head in a region.
fn room_for(words: usize) -> *mut usize {
    thread_local! {
        /// The next free word of the region of this thread, and how many follow.
        static FREE: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
    }
    let (mut next, mut free) = FREE.with(Cell::get);
    if free < words {
        let region: &'static mut [usize] = Box::leak(vec![0; REGION / size_of::<usize>()].into_boxed_slice());
        (next, free) = (region.as_mut_ptr() as usize, region.len());
        let is_noted = REGIONS.iter().any(|region| region.compare_exchange(0, next, Ordering::Relaxed, Ordering::Relaxed).is_ok());
        assert!(is_noted && free >= words, "too many tables of classes of .NET");
    }
    FREE.with(|room| room.set((next + words * size_of::<usize>(), free - words)));
    next as *mut usize
}

/// The module path of the types of the classes of .NET: its address tells them from all others.
static MANAGED: &str = "avalonia";

// ---- the slots ----------------------------------------------------------------------------------

fn measure_slot(this: &Layoutable, available: Size) -> Size {
    if let Some((peer, calls)) = managed(this.upcast()) {
        let (mut width, mut height) = (f64::NAN, f64::NAN);
        // SAFETY: .NET gave the function and the data for this object.
        let status = unsafe { (calls.measure)(peer.data, available.width, available.height, &mut width, &mut height) };
        crate::changes::take();
        if status >= 0 && width.is_finite() && height.is_finite() {
            return Size::new(width, height);
        }
        if status < 0 {
            // The override threw: .NET throws it again where it called the layout.
            return Size::default();
        }
    }
    (original_table(this).measure_override)(this, available)
}

/// The size an override of .NET returns is known for the size it was given and for no other.
fn no_hold_slot(_this: &Layoutable, _constraint: Size) -> Option<MeasureHold> {
    None
}

fn arrange_slot(this: &Layoutable, final_size: Size) -> Size {
    if let Some((peer, calls)) = managed(this.upcast()) {
        let (mut width, mut height) = (f64::NAN, f64::NAN);
        // SAFETY: as in `measure_slot`.
        let status = unsafe { (calls.arrange)(peer.data, final_size.width, final_size.height, &mut width, &mut height) };
        crate::changes::take();
        if status >= 0 && width.is_finite() && height.is_finite() {
            return Size::new(width, height);
        }
        if status < 0 {
            return final_size;
        }
    }
    (original_table(this).arrange_override)(this, final_size)
}

fn arrange_core_slot(this: &Layoutable, rect: Rect) {
    let visual: &Visual = this.upcast();
    let before = visual.bounds();
    (original_table(this).arrange_core)(this, rect);
    let after = visual.bounds();
    if before != after {
        if let Some((peer, calls)) = managed(this.upcast()) {
            let (old, new) = (rect_values(before), rect_values(after));
            // SAFETY: as in `measure_slot`; the values live through the call.
            unsafe { (calls.bounds_changed)(peer.data, old.as_ptr(), new.as_ptr()) };
        }
    }
}

fn measure_invalidated_slot(this: &Layoutable) {
    (original_table(this).on_measure_invalidated)(this);
    if let Some((peer, calls)) = managed(this.upcast()) {
        // SAFETY: as in `measure_slot`.
        unsafe { (calls.measure_invalidated)(peer.data) };
    }
}

fn data_context_begin_slot(this: &StyledElement) {
    (original_table(this).on_data_context_begin_update)(this);
    tell_data_context(this, true);
}

fn data_context_end_slot(this: &StyledElement) {
    (original_table(this).on_data_context_end_update)(this);
    tell_data_context(this, false);
}

fn tell_data_context(this: &StyledElement, is_begin: bool) {
    // The data context of FerroUI gets the same value, in an update of its own.
    let property = crate::slots::DATA_CONTEXT_OF_NET.with(Cell::get);
    if !property.is_some_and(|property| ferroui_base::language_binding::is_updating_data_context(this, property)) {
        return;
    }
    if let Some((peer, calls)) = managed(this.upcast()) {
        // SAFETY: as in `measure_slot`.
        unsafe { (calls.data_context)(peer.data, is_begin) };
    }
}

fn render_slot(this: &Visual, context: &mut DrawingContext<'_>) {
    (original_table(this).render)(this, context);
    if let Some((peer, calls)) = managed(this.upcast()) {
        // SAFETY: as in `measure_slot`; the token is the context while the call runs.
        run_managed_render(context, |token| unsafe { (calls.render)(peer.data, token) });
    }
}

/// The address of the root of the template a control has.
fn template_child_of(this: &Layoutable) -> usize {
    let visual: &Visual = this.upcast();
    visual.visual_children_snapshot().and_then(|children| children.first().map(|child| address_of(root(child)))).unwrap_or(0)
}

/// Tells .NET when the root its template built is gone: the control has no template any more, or one of a theme.
fn change_template_slot(this: &Layoutable) {
    let before = template_child_of(this);
    (original_table(this).apply_template)(this);
    let after = template_child_of(this);
    if before == after {
        return;
    }
    let Some((peer, calls)) = managed(this.upcast()) else {
        return;
    };
    if peer.template_child != 0 && peer.template_child != after {
        set_template_child(this.upcast(), 0);
        // SAFETY: as in `measure_slot`.
        unsafe { (calls.build_template)(peer.data, std::ptr::null_mut(), 0) };
    }
}

fn set_template_child(object: &FerroObject, child: usize) {
    if let Some(record) = record_of(object) {
        record.template_child.set(child);
    }
}

fn apply_template_slot(this: &TemplatedControl, e: &TemplateAppliedEventArgs) {
    (original_table(this).on_apply_template)(this, e);
    if let Some((peer, calls)) = managed(this.upcast()) {
        // SAFETY: as in `measure_slot`.
        unsafe { (calls.template_applied)(peer.data) };
    }
}

/// The element of `control` for a call, as a handle that is released after it.
pub(crate) fn with_element<R>(control: &Ref<Control>, call: impl FnOnce(FerroHandle) -> R) -> Option<R> {
    let handle = handle_of(control.clone().upcast())?;
    let result = call(handle);
    ferroui_capi::ferro_release(handle);
    Some(result)
}

/// The control of a handle .NET returned: .NET keeps its own reference.
fn control_of(handle: FerroHandle) -> Option<Ref<Control>> {
    object_of(handle)?.cast::<Control>()
}

/// Where a container is, for a call: .NET has its object there.
fn place_of(container: &Ref<Control>) -> *const c_void {
    std::ptr::from_ref::<FerroObject>((**container).upcast()).cast()
}

fn needs_container_slot(this: &ItemsControl, item: &Option<BoxedValue>, index: i32) -> (bool, Option<RecycleKey>) {
    if let Some((peer, calls)) = managed(this.upcast()) {
        let mut key = 0_i64;
        // SAFETY: as in `measure_slot`.
        let needs = unsafe { (calls.needs_container)(peer.data, index, &mut key) };
        // An item that is its own container is created by `create_container_slot` as well: the list of the
        // items holds tokens, not elements. It has no key, so it is never given to another item.
        return (true, (needs && key != 0).then_some(RecycleKey::Id(key as u64)));
    }
    (original_table(this).needs_container_override)(this, item, index)
}

fn create_container_slot(
    this: &ItemsControl,
    item: &Option<BoxedValue>,
    index: i32,
    recycle_key: Option<RecycleKey>,
) -> Ref<Control> {
    if let Some((peer, calls)) = managed(this.upcast()) {
        let key = if let Some(RecycleKey::Id(key)) = recycle_key { key as i64 } else { 0 };
        // SAFETY: as in `measure_slot`.
        if let Some(control) = control_of(unsafe { (calls.create_container)(peer.data, index, key) }) {
            return control;
        }
        return ContentPresenter::new().upcast();
    }
    (original_table(this).create_container_for_item_override)(this, item, index, recycle_key)
}

fn prepare_container_slot(this: &ItemsControl, container: &Ref<Control>, item: &Option<BoxedValue>, index: i32) {
    match managed(this.upcast()) {
        // SAFETY: as in `measure_slot`.
        Some((peer, calls)) => {
            unsafe { (calls.prepare_container)(peer.data, place_of(container), index) };
            let object: &FerroObject = this.upcast();
            if let Some(tabs) = object.downcast_ref::<TabControl>() {
                tabs.prepare_tab(container, index);
            }
        }
        None => (original_table(this).prepare_container_for_item_override)(this, container, item, index),
    }
}

fn container_prepared_slot(this: &ItemsControl, container: &Ref<Control>, item: &Option<BoxedValue>, index: i32) {
    // An item of a tree passes this on to its tree, which is another object with another .NET one.
    let object: &FerroObject = this.upcast();
    if !object.is::<TreeViewItem>() {
        (original_table(this).container_for_item_prepared_override)(this, container, item, index);
    }
    if let Some((peer, calls)) = managed(this.upcast()) {
        // SAFETY: as in `measure_slot`.
        unsafe { (calls.container_prepared)(peer.data, place_of(container), index) };
    }
}

/// Tells .NET whose items a panel shows that makes only the containers that are seen.
fn panel_hosted_slot(this: &VirtualizingPanel, before: Option<&Ref<ItemsControl>>) {
    (original_table(this).on_items_control_changed)(this, before);
    if let Some((peer, calls)) = managed(this.upcast()) {
        let control = this.items_control().map(|control| place_of(&control.upcast()));
        // SAFETY: as in `measure_slot`; the presenter has the control through the call.
        unsafe { (calls.panel_hosted)(peer.data, control.unwrap_or(std::ptr::null())) };
    }
}

fn container_index_changed_slot(this: &ItemsControl, container: &Ref<Control>, old_index: i32, new_index: i32) {
    (original_table(this).container_index_changed_override)(this, container, old_index, new_index);
    if let Some((peer, calls)) = managed(this.upcast()) {
        // SAFETY: as in `measure_slot`.
        unsafe { (calls.container_index_changed)(peer.data, place_of(container), old_index, new_index) };
    }
}

fn clear_container_slot(this: &ItemsControl, container: &Ref<Control>) {
    // The class first: what it takes from the container is not a change of the selection.
    let object: &FerroObject = this.upcast();
    if !object.is::<TreeViewItem>() {
        (original_table(this).clear_container_for_item_override)(this, container);
    }
    if let Some((peer, calls)) = managed(this.upcast()) {
        // SAFETY: as in `measure_slot`.
        unsafe { (calls.clear_container)(peer.data, place_of(container)) };
    }
}

/// What .NET makes for a call without a template: the content of a flyout, the geometry of a shape.
fn built(object: &FerroObject) -> Option<Ref<FerroObject>> {
    let (peer, calls) = managed(object)?;
    // SAFETY: as in `measure_slot`.
    object_of(unsafe { (calls.build_template)(peer.data, std::ptr::null_mut(), 0) })
}

fn create_presenter_slot(this: &PopupFlyoutBase) -> Ref<Control> {
    let made = built(this.upcast()).and_then(|object| object.cast::<Control>());
    made.unwrap_or_else(|| (original_table(this).create_presenter)(this))
}

fn create_geometry_slot(this: &Shape) -> Option<Ref<Geometry>> {
    built(this.upcast())?.cast::<Geometry>()
}

/// .NET makes the geometry of its shape anew.
fn update_geometry_slot(_this: &Shape, _geometry: &Ref<Geometry>) -> bool {
    false
}

// ---- the tables ---------------------------------------------------------------------------------

/// The size of the virtual table of the class of an object.
fn table_size(class: &'static TypeInfo) -> Option<usize> {
    if std::ptr::eq(class, FerroObject::TYPE) {
        return Some(std::mem::size_of::<FerroObjectVTable>());
    }
    // They add no function to the table.
    let class = if std::ptr::eq(class, ManagedRange::TYPE) {
        RangeBase::TYPE
    } else if std::ptr::eq(class, ManagedRecognizer::TYPE) {
        GestureRecognizer::TYPE
    } else {
        class
    };
    let size_of = |class: &TypeInfo| crate::table_sizes::SIZES.iter().find(|(known, _)| std::ptr::eq(*known, class)).map(|(_, size)| *size);
    // A class these two crates keep to themselves adds none either (`generate_avalonia_ids.py` looks for that).
    let is_kept = |class: &TypeInfo| matches!(class.module_path().split("::").next(), Some("ferroui_base" | "ferroui_controls"));
    let mut above = Some(class);
    while let Some(class) = above {
        if let Some(size) = size_of(class) {
            return Some(size);
        }
        above = class.base_type().filter(|_| is_kept(class));
    }
    None
}

/// The table of the class `original` with the slots of `hooks` replaced: made once for each.
fn patched(original: *const FerroObjectVTable, size: usize, hooks: u32, class: *const ManagedClass, object: &FerroObject) -> *const () {
    let key = (original as usize, class as usize, hooks);
    if let Some(head) = TABLES.with(|tables| tables.borrow().get(&key).copied()) {
        // SAFETY: the table follows its head.
        return unsafe { (head as *const PatchedHead).add(1) } as *const ();
    }
    let words = (std::mem::size_of::<PatchedHead>() + size).div_ceil(std::mem::size_of::<usize>());
    let head = room_for(words) as *mut PatchedHead;
    // SAFETY: the block holds the head and `size` bytes after it, and `original` is the table of the
    // most-derived class of `object`, `size` bytes long (`table_size`). A table is `#[repr(C)]` and starts
    // with the table of its base, so the part of a base class is written where the object derives from it.
    unsafe {
        head.write(PatchedHead { magic: MAGIC, original, class });
        let table = head.add(1) as *mut u8;
        std::ptr::copy_nonoverlapping(original as *const u8, table, size);
        if !class.is_null() {
            let root = &mut *(table as *mut FerroObjectVTable);
            root.type_info = (*class).type_info;
            root.on_property_changed_core = crate::store::changed_slot;
            if object.is::<StyledElement>() {
                (*(table as *mut StyledTable)).style_key_override = style_key_slot;
                if hooks & HOOK_DATA_CONTEXT != 0 {
                    (*(table as *mut StyledTable)).on_data_context_begin_update = data_context_begin_slot;
                    (*(table as *mut StyledTable)).on_data_context_end_update = data_context_end_slot;
                }
            }
            if object.is::<Visual>() {
                crate::managed_trees::patch_visual(table);
            }
        }
        if hooks & HOOK_PLACES != 0 {
            (*(table as *mut FerroObjectVTable)).on_property_changed_core = crate::managed_trees::placed_slot;
        }
        if hooks & HOOK_TREES != 0 {
            crate::managed_trees::patch(table, object);
        }
        if hooks & HOOK_ROOT != 0 {
            crate::managed_trees::patch_root(table, object);
        }
        if object.is::<Visual>() && hooks & HOOK_RENDER != 0 {
            (*(table as *mut VisualTable)).render = render_slot;
        }
        if object.is::<Layoutable>() {
            let layout = &mut *(table as *mut LayoutTable);
            if hooks & HOOK_MEASURE != 0 {
                layout.measure_override = measure_slot;
                layout.measure_hold_override = no_hold_slot;
            }
            if hooks & HOOK_ARRANGE != 0 {
                layout.arrange_override = arrange_slot;
            }
            if hooks & HOOK_BOUNDS != 0 {
                layout.arrange_core = arrange_core_slot;
            }
            if hooks & HOOK_MEASURE_INVALIDATED != 0 {
                layout.on_measure_invalidated = measure_invalidated_slot;
            }
        }
        if object.is::<InputElement>() && hooks & HOOK_INPUT != 0 {
            crate::managed_events::patch(&mut *(table as *mut InputTable));
        }
        if object.is::<Control>() && hooks & HOOK_LOAD != 0 {
            crate::managed_events::patch_load(&mut *(table as *mut <Control as ObjectType>::VTable));
        }
        if object.is::<GestureRecognizer>() && hooks & HOOK_GESTURES != 0 {
            crate::managed_gestures::patch(&mut *(table as *mut GestureTable));
        }
        if hooks & HOOK_MEMBERS != 0 {
            crate::managed_events::patch_members(table, object);
        }
        if object.is::<PopupFlyoutBase>() && hooks & HOOK_TEMPLATE != 0 {
            (*(table as *mut <PopupFlyoutBase as ObjectType>::VTable)).create_presenter = create_presenter_slot;
        }
        if object.is::<Shape>() && hooks & HOOK_TEMPLATE != 0 {
            let shape = &mut *(table as *mut <Shape as ObjectType>::VTable);
            shape.create_defining_geometry = create_geometry_slot;
            shape.update_defining_geometry = update_geometry_slot;
        }
        if object.is::<TemplatedControl>() && hooks & HOOK_TEMPLATE != 0 {
            (*(table as *mut LayoutTable)).apply_template = change_template_slot;
            (*(table as *mut TemplatedTable)).on_apply_template = apply_template_slot;
        }
        if object.is::<ItemsControl>() && hooks & HOOK_ITEMS != 0 {
            let items = &mut *(table as *mut ItemsTable);
            items.needs_container_override = needs_container_slot;
            items.create_container_for_item_override = create_container_slot;
            items.prepare_container_for_item_override = prepare_container_slot;
            items.container_for_item_prepared_override = container_prepared_slot;
            items.container_index_changed_override = container_index_changed_slot;
            items.clear_container_for_item_override = clear_container_slot;
        }
        if object.is::<VirtualizingPanel>() && hooks & HOOK_ITEMS != 0 {
            (*(table as *mut <VirtualizingPanel as ObjectType>::VTable)).on_items_control_changed = panel_hosted_slot;
        }
        let head: &'static PatchedHead = &*head;
        TABLES.with(|tables| tables.borrow_mut().insert(key, head));
        (head as *const PatchedHead).add(1) as *const ()
    }
}

/// Gives an object the table of its class with the slots of `hooks`, and of the class of .NET it is made for. `false` for a class
/// whose table this module does not know.
fn give_table(object: &FerroObject, hooks: u32, class: *const ManagedClass) -> bool {
    let table = FerroObject::vtable_of::<FerroObject>(object) as *const FerroObjectVTable;
    // SAFETY: a patched table follows its head.
    let original = if is_patched(object) { unsafe { (*(table as *const PatchedHead).sub(1)).original } } else { table };
    // SAFETY: a class lives as long as the process.
    let known = unsafe { class.as_ref() }.or_else(|| class_of(object));
    let Some(size) = known.map_or_else(|| table_size(object.get_type()), |class| class.table_size) else {
        return false;
    };
    let table = patched(original, size, hooks, class, object);
    // SAFETY: the table is a copy of the one of the most-derived class of the object, which is
    // instantiated: its reference to itself is set, and the one given here is not kept.
    unsafe { object.attach(Weak::<()>::new(), table) };
    true
}

// ---- the classes of .NET ------------------------------------------------------------------------

/// A class of .NET that derives from one of FerroUI, or from another of .NET. It is a type of FerroUI: selectors, themes,
/// properties and their defaults know it.
pub struct ManagedClass {
    type_info: &'static TypeInfo,
    /// The class of FerroUI its objects are made as.
    made_as: &'static TypeInfo,
    /// The class whose theme its objects have.
    style_key: Cell<&'static TypeInfo>,
    /// The size of the virtual table of `made_as`, none where this module does not know it.
    table_size: Option<usize>,
    /// What makes an object of the class and the table it gets, known from the first one.
    maker: Cell<Option<Maker>>,
    /// The members its objects override, once .NET has told them: they are known to FerroUI from the moment they are made.
    hooks: Cell<Option<u32>>,
}

#[derive(Clone, Copy)]
struct Maker {
    make: fn() -> Ref<FerroObject>,
    table: *const (),
}

/// Whether a type is a class of .NET.
pub(crate) fn is_managed(class: &TypeInfo) -> bool {
    std::ptr::eq(class.module_path().as_ptr(), MANAGED.as_ptr())
}

type StyledTable = <StyledElement as ObjectType>::VTable;

/// The class of .NET of an object.
pub(crate) fn class_of(object: &FerroObject) -> Option<&'static ManagedClass> {
    if !is_patched(object) {
        return None;
    }
    let table = FerroObject::vtable_of::<FerroObject>(object) as *const FerroObjectVTable;
    // SAFETY: a patched table follows its head; a class lives as long as the process.
    unsafe { (*(table as *const PatchedHead).sub(1)).class.as_ref() }
}

fn style_key_slot(this: &StyledElement) -> &'static TypeInfo {
    class_of(this.upcast()).map_or_else(|| (original_table(this).style_key_override)(this), |class| class.style_key.get())
}

ferroui_base::ferro_thread_local! {
    /// The classes of .NET by the address of their type.
    static CLASSES: RefCell<Addresses<&'static ManagedClass>> = RefCell::new(Addresses::default());
}

/// The type of the class of FerroUI with the type ID `id`, null for none; 0 is the class of all objects. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_type(id: i64) -> *const TypeInfo {
    if id == 0 {
        return FerroObject::TYPE;
    }
    ferroui_capi::type_of(id).map_or(std::ptr::null(), |type_info| type_info as *const TypeInfo)
}

/// The class an object of `class` is made as: for one that can not be made and that applications derive from, the simplest that can.
fn stand_in(class: &'static TypeInfo) -> &'static TypeInfo {
    let is = |abstract_class: &'static TypeInfo| std::ptr::eq(class, abstract_class);
    if is(RangeBase::TYPE) {
        ManagedRange::TYPE
    } else if is(GestureRecognizer::TYPE) {
        ManagedRecognizer::TYPE
    } else if is(Shape::TYPE) {
        Path::TYPE
    } else if is(ferroui_base::controls::ResourceProvider::TYPE) {
        crate::managed_resources::ManagedProvider::TYPE
    } else if is(PopupFlyoutBase::TYPE) {
        Flyout::TYPE
    } else {
        class
    }
}

/// Makes the class `name` of .NET a type of FerroUI that derives from `parent`. UI thread only.
///
/// # Safety
/// `name` has `length` bytes of UTF-8; `parent` is a type this module gave.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_class(name: *const u8, length: i32, parent: *const TypeInfo) -> *const TypeInfo {
    // SAFETY: the caller's.
    let (name, parent) = unsafe { (std::slice::from_raw_parts(name, length as usize), &*parent) };
    let name: &'static str = Box::leak(String::from_utf8_lossy(name).into_owned().into_boxed_str());
    let identity: &'static TypeIdentity = Box::leak(Box::new(TypeIdentity::new(name)));
    let type_info: &'static TypeInfo = Box::leak(Box::new(
        TypeInfo::new(name, Some(parent))
            .with_identity(identity)
            .with_module_path(MANAGED)
            // What an object inherits is raised on it only where somebody hears it: `changed_slot` does nothing else.
            .with_change_handler_layer(ChangeHandlerLayer::Stated(InheritedReactions::to(|_| InheritedReaction::While(crate::store::hears_inherited)))),
    ));
    let above = CLASSES.with(|classes| classes.borrow().get(&(parent as *const TypeInfo as usize)).copied());
    let made_as = above.map_or_else(|| stand_in(parent), |class| class.made_as);
    let style_key = if std::ptr::eq(made_as, stand_in(parent)) { parent } else { made_as };
    let class: &'static ManagedClass = Box::leak(Box::new(ManagedClass { type_info, made_as, style_key: Cell::new(style_key), table_size: table_size(made_as), maker: Cell::new(None), hooks: Cell::new(None) }));
    CLASSES.with(|classes| classes.borrow_mut().insert(type_info as *const TypeInfo as usize, class));
    type_info
}

/// Has the objects of a class of .NET take the theme of the class `key`. UI thread only.
///
/// # Safety
/// Both are types this module gave.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_class_style_key(class: *const TypeInfo, key: *const TypeInfo) {
    if let Some(class) = CLASSES.with(|classes| classes.borrow().get(&(class as usize)).copied()) {
        // SAFETY: the caller's.
        class.style_key.set(unsafe { &*key });
    }
}

/// The members the objects of a class of .NET override (`HOOK_…`), for all that are made from now on. UI thread only.
///
/// # Safety
/// `class` is a type this module gave.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_class_hooks(class: *const TypeInfo, hooks: u32) {
    if let Some(class) = CLASSES.with(|classes| classes.borrow().get(&(class as usize)).copied()) {
        class.hooks.set(Some(hooks));
        crate::managed_scroll::listen(hooks);
        // The next object gets the table with them.
        class.maker.set(None);
    }
}

/// Makes an object for a class of .NET the first time, and notes how, or one of the nearest class above it that can be made.
fn make_first(made_as: &'static TypeInfo, managed: Option<&'static ManagedClass>) -> Ref<FerroObject> {
    let mut above = Some(made_as);
    let make: fn() -> Ref<FerroObject> = loop {
        match above {
            Some(class) if !std::ptr::eq(class, FerroObject::TYPE) => match class.default_constructor() {
                Some(constructor) => break constructor,
                None => above = class.base_type(),
            },
            _ => break FerroObject::new,
        }
    };
    let object = make();
    match managed {
        Some(class) if std::ptr::eq(class.made_as, object.get_type()) && give_table(&object, class.hooks.get().unwrap_or(0), class) => {
            let table = FerroObject::vtable_of::<FerroObject>(&object) as *const FerroObjectVTable as *const ();
            class.maker.set(Some(Maker { make, table }));
        }
        // Its table is not known here: a handler of the object tells its changes.
        _ => drop(object.add_property_changed_handler(Rc::new(|change| crate::store::tell(change.sender(), change)))),
    }
    object
}

/// An object made for .NET: where it is, its record, and its handle.
#[repr(C)]
pub struct Made {
    pub object: *const FerroObject,
    pub record: *const Record,
    pub handle: FerroHandle,
}

/// Makes `count` objects of FerroUI for objects of .NET whose class is `class`, and writes where they are to `made`: how many there
/// are, fewer for a failure, and one of what may not wait until .NET asks for it. The record of one has a weak `GCHandle` nobody uses, where there is
/// one, else .NET writes one there. The object of a class
/// that can not be made is one of the nearest class above it that can. UI thread only.
///
/// # Safety
/// `class` is a type this module gave; `made` has room for `count`.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_make(class: *const TypeInfo, count: i32, made: *mut Made) -> i32 {
    crate::managed_released::if_waiting();
    let managed = CLASSES.with(|classes| classes.borrow().get(&(class as usize)).copied());
    // SAFETY: the caller's.
    let made_as: &'static TypeInfo = managed.map_or_else(|| unsafe { &*class }, |class| class.made_as);
    // What is no part of a tree, a window or a popup does something when it is made.
    let can_wait = Visual::TYPE.is_assignable_from(made_as) && !TopLevel::TYPE.is_assignable_from(made_as) && !Popup::TYPE.is_assignable_from(made_as);
    let count = if can_wait { count } else { count.min(1) };
    let mut ready = 0;
    let is_style = ferroui_base::styling::StyleBase::TYPE.is_assignable_from(made_as);
    let connects = needs_connection(made_as) || managed.and_then(|class| class.hooks.get()).unwrap_or(0) & HOOK_SIGNALS != 0;
    status_of(|| {
        while ready < count {
            let maker = managed.and_then(|class| class.maker.get());
            let object = match maker {
                Some(maker) => {
                    let object = (maker.make)();
                    // SAFETY: the table is the one of the class for what this constructor makes, as `give_table` gave it to the first;
                    // the object is instantiated.
                    unsafe { object.attach(Weak::<()>::new(), maker.table) };
                    object
                }
                None => make_first(made_as, managed),
            };
            let address: *const FerroObject = &*object;
            let Some(handle) = ferroui_capi::handle_of(object) else { return };
            // SAFETY: the handle keeps the object.
            let object = unsafe { &*address };
            let record = give_first_record(object);
            if is_style {
                crate::managed_styles::connect(object);
            }
            if let Some(hooks) = managed.and_then(|class| class.hooks.get()).filter(|_| maker.is_some() || class_of(object).is_some()) {
                record.set_hooks(hooks);
                record.is_known.set(true);
                if hooks & HOOK_ITEMS != 0 {
                    crate::managed_selection::listen();
                }
                if hooks & HOOK_ROOT != 0 {
                    crate::managed_trees::make_root(object);
                }
                if connects {
                    connect(&object.to_ref());
                }
            }
            record.data.set(crate::managed_released::ferro_avalonia_unused_weak());
            // SAFETY: the caller's.
            unsafe { made.add(ready as usize).write(Made { object: address, record, handle }) };
            ready += 1;
        }
    });
    ready
}

/// An element has all its first values: it is initialized, as by the end of its markup. UI thread only.
///
/// # Safety
/// `object` is the address of an object.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_initialized(object: *const FerroObject) -> FerroStatus {
    // SAFETY: the caller's.
    let object = unsafe { &*object };
    let Some(element) = object.downcast_ref::<StyledElement>() else { return FERRO_TYPE_MISMATCH };
    status_of(|| element.initialize_if_needed())
}

/// Forgets the .NET object of an element, whose weak `GCHandle` is `data`: called when .NET releases `handle`, which it holds still. An
/// element that was shown on after its object was gone may have another one by now, which stays.
pub(crate) fn forget(handle: FerroHandle, data: *mut c_void) {
    // The lower half of a handle is the number of the record.
    if let Some(address) = take_from(handle as u32, data) {
        forget_held(address);
    }
}

/// Forgets what is in a table by the address of an object ([`hold`]).
#[cold]
fn forget_held(address: usize) {
    if let Some(handler) = TOLD.with(|told| told.borrow_mut().remove(&address)) {
        // SAFETY: .NET holds the object until the release this is of has ended.
        unsafe { &*(address as *const FerroObject) }.remove_property_changed_handler(handler);
    }
    OWNERS.with(|owners| owners.borrow_mut().remove(&address));
    crate::managed_scroll::forget(address);
    crate::managed_resources::forget(address);
    crate::managed_search::forget(address);
    crate::managed_selection::forget(address);
    // Dropped outside the borrow: ending a subscription calls the element.
    let held = (
        SUBSCRIPTIONS.with(|all| all.borrow_mut().remove(&address)),
        ITEMS.with(|items| items.borrow_mut().remove(&address)),
    );
    drop(held);
}

/// Sets what .NET does for its elements. Once, before the first element. UI thread only.
///
/// # Safety
/// `callbacks` points to a table of functions that live as long as the process.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_managed_callbacks(callbacks: *const ManagedCallbacks) -> FerroStatus {
    if callbacks.is_null() {
        return FERRO_NULL_POINTER;
    }
    // SAFETY: the caller's.
    let table = unsafe { *callbacks };
    // Once for a program: the functions stay as long as it runs.
    CALLBACKS.with(|slot| slot.set(Some(Box::leak(Box::new(table)))));
    FERRO_OK
}

/// Makes `data`, a weak `GCHandle`, the .NET object of an element, whose class overrides the members of
/// `hooks`. Called again, it changes them. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_managed_attach(handle: FerroHandle, data: *mut c_void, hooks: u32) -> FerroStatus {
    let Some(object) = object_of(handle) else {
        return FERRO_BAD_HANDLE;
    };
    let before = peer_of(&object);
    let hooks = hooks | before.map_or(0, |peer| peer.hooks);
    if hooks != before.map_or(0, |peer| peer.hooks) && !give_table(&object, hooks, class_of(&object).map_or(std::ptr::null(), |class| class)) {
        return FERRO_TYPE_MISMATCH;
    }
    let record = give_record(&object);
    record.data.set(data);
    record.set_hooks(hooks);
    record.is_known.set(true);
    // Something may be known of an element from before it had an object of .NET.
    hold(&object);
    crate::managed_scroll::listen(hooks);
    if hooks & HOOK_ROOT != 0 && before.is_none_or(|peer| peer.hooks & HOOK_ROOT == 0) {
        crate::managed_trees::make_root(&object);
    }
    if hooks & HOOK_ITEMS != 0 {
        crate::managed_selection::listen();
    }
    if before.is_none() && class_of(&object).is_none() {
        // An object FerroUI made: no table of a class of .NET tells its changes.
        let handler = object.add_property_changed_handler(Rc::new(|change| crate::store::tell(change.sender(), change)));
        if let Some(before) = TOLD.with(|told| told.borrow_mut().insert(address_of(&object), handler)) {
            object.remove_property_changed_handler(before);
        }
    }
    if before.is_none_or(|peer| !peer.is_known) {
        connect(&object);
    }
    FERRO_OK
}

/// An object got a template of .NET: it asks when that is applied.
pub(crate) fn hear_template(object: &FerroObject) {
    if let Some((record, handle)) = record_of(object).filter(|record| record.hooks.get() & HOOK_TEMPLATE == 0).zip(ferroui_capi::known_handle(object)) {
        ferro_avalonia_managed_attach(handle, record.data.get(), HOOK_TEMPLATE);
    }
}

/// Whether [`connect`] does anything for the objects of a class that have no events FerroUI tells (`HOOK_SIGNALS`).
fn needs_connection(class: &'static TypeInfo) -> bool {
    let known: [&TypeInfo; 7] = [
        Window::TYPE,
        ferroui_controls::TabItem::TYPE,
        ferroui_controls::primitives::FlyoutBase::TYPE,
        ferroui_controls::ContextMenu::TYPE,
        ferroui_controls::CommandBar::TYPE,
        ferroui_controls::Page::TYPE,
        ferroui_controls::ScrollViewer::TYPE,
    ];
    known.iter().any(|known| known.is_assignable_from(class))
}

/// What an element FerroUI tells .NET of needs beyond its table.
fn connect(object: &Ref<FerroObject>) {
    if let Some(window) = object.cast::<Window>() {
        connect_window(&window);
    } else if let Some(tab) = object.downcast_ref::<ferroui_controls::TabItem>() {
        // The styles of .NET show which tab is selected.
        tab.leave_indicator_to_theme();
    } else if let Some(bar) = object.downcast_ref::<ferroui_controls::CommandBar>() {
        crate::managed_lists::connect(object, bar);
    } else if let Some(page) = object.downcast_ref::<ferroui_controls::Page>() {
        crate::managed_pages::connect(page);
    } else if let Some(viewer) = object.downcast_ref::<ferroui_controls::ScrollViewer>() {
        crate::managed_scroll::connect(viewer);
    } else if let Some(settings) = object.downcast_ref::<ferroui_controls::PipsPagerTemplateSettings>() {
        crate::managed_made::connect(object, settings);
    }
    crate::managed_popups::connect(object);
    if peer_of(object).is_some_and(|peer| peer.hooks & HOOK_SIGNALS != 0) {
        crate::managed_events::connect_signals(object);
    }
}

/// Tells .NET when a window closes, whoever closes it.
fn connect_window(window: &Ref<Window>) {
    let weak = window.downgrade();
    window
        .closing(move |args| {
            let Some(window) = weak.upgrade() else { return };
            if let Some((peer, calls)) = managed(root(&window)) {
                // SAFETY: .NET gave the function and the data for this object.
                if unsafe { (calls.closing)(peer.data, args.close_reason() as i32, args.is_programmatic()) } {
                    args.set_cancel(true);
                }
            }
        })
        .detach();
    let weak = window.downgrade();
    window
        .closed(move || {
            let Some(window) = weak.upgrade() else { return };
            if let Some((peer, calls)) = managed(root(&window)) {
                // SAFETY: as above.
                unsafe { (calls.closed)(peer.data) };
            }
        })
        .detach();
}

/// Closes a window as its `close` does: the events tell .NET, which may cancel it. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_window_close(window: FerroHandle) -> FerroStatus {
    let Some(window) = object_of(window).and_then(|object| object.cast::<Window>()) else {
        return FERRO_BAD_HANDLE;
    };
    status_of(|| window.close())
}

/// Sets the scaling of a headless window: the layout rounds to its pixels. UI thread only.
#[cfg(feature = "headless")]
#[no_mangle]
pub extern "C" fn ferro_avalonia_window_set_scaling(window: FerroHandle, scaling: f64) -> FerroStatus {
    use ferroui_headless::HeadlessWindowExtensions;
    let Some(window) = object_of(window).and_then(|object| object.cast::<TopLevel>()) else {
        return FERRO_BAD_HANDLE;
    };
    if !(scaling > 0.0 && scaling.is_finite()) {
        return FERRO_INVALID_ARGUMENT;
    }
    status_of(|| window.set_render_scaling(scaling))
}

#[cfg(not(feature = "headless"))]
#[no_mangle]
pub extern "C" fn ferro_avalonia_window_set_scaling(_window: FerroHandle, _scaling: f64) -> FerroStatus {
    ferroui_capi::FERRO_NOT_SUPPORTED
}

/// Hides a window. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_window_hide(window: FerroHandle) -> FerroStatus {
    let Some(window) = object_of(window).and_then(|object| object.cast::<Window>()) else {
        return FERRO_BAD_HANDLE;
    };
    status_of(|| WindowBaseImpl::hide(&*window))
}

/// The `GCHandle` of the .NET object of an element, null where it has none. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_managed_data(handle: FerroHandle) -> *mut c_void {
    let _leaf = leaf();
    object_of(handle).and_then(|object| peer_of(&object)).map_or(std::ptr::null_mut(), |peer| peer.data)
}

// ---- the layout ---------------------------------------------------------------------------------

fn rect_values(rect: Rect) -> [f64; 4] {
    [rect.x, rect.y, rect.width, rect.height]
}

pub(crate) fn status_of(call: impl FnOnce()) -> FerroStatus {
    ferroui_capi::call(call)
}

fn with_layoutable(handle: FerroHandle, call: impl FnOnce(&Layoutable)) -> FerroStatus {
    let Some(object) = object_of(handle) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(element) = object.downcast_ref::<Layoutable>() else {
        return FERRO_TYPE_MISMATCH;
    };
    status_of(|| call(element))
}

unsafe fn base_layout(
    handle: FerroHandle,
    size: Size,
    out: *mut f64,
    call: impl FnOnce(&'static LayoutTable, &Layoutable, Size) -> Size,
) -> FerroStatus {
    if out.is_null() {
        return FERRO_NULL_POINTER;
    }
    with_layoutable(handle, |element| {
        let result = call(original(element), element, size);
        // SAFETY: the caller gives two values.
        unsafe {
            *out = result.width;
            *out.add(1) = result.height;
        }
    })
}

/// `base.MeasureOverride(size)`: the measure of the FerroUI class of the element. `out` has two values.
/// UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_base_measure(h: FerroHandle, width: f64, height: f64, out: *mut f64) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { base_layout(h, Size::new(width, height), out, |table, element, size| (table.measure_override)(element, size)) }
}

/// `base.ArrangeOverride(size)`: as [`ferro_avalonia_base_measure`]. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_base_arrange(h: FerroHandle, width: f64, height: f64, out: *mut f64) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { base_layout(h, Size::new(width, height), out, |table, element, size| (table.arrange_override)(element, size)) }
}

/// Builds the visual tree of a templated control (`Layoutable::apply_template`). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_apply_template(handle: FerroHandle) -> FerroStatus {
    with_layoutable(handle, Layoutable::apply_template)
}

/// Where .NET reads what the layout knows of an element.
#[no_mangle]
pub extern "C" fn ferro_avalonia_layout_places() -> ferroui_base::layout::LayoutPlaces {
    Layoutable::PLACES
}

/// Turns the events of the layout of an element on or off: 1, `effective_viewport_changed`; 2,
/// `layout_updated`. The element has a .NET object. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_layout_events(handle: FerroHandle, event: i32, on: bool) -> FerroStatus {
    let Some(object) = object_of(handle) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(element) = object.downcast_ref::<Layoutable>() else {
        return FERRO_TYPE_MISMATCH;
    };
    let weak = element.to_ref().downgrade();
    let subscription = match (event, on) {
        (_, false) => None,
        (1, true) => Some(element.effective_viewport_changed(move |e| {
            let Some(element) = weak.upgrade() else {
                return;
            };
            if let Some((peer, calls)) = managed(root(&element)) {
                let viewport = rect_values(e.effective_viewport());
                // SAFETY: .NET gave the function and the data for this object.
                unsafe { (calls.effective_viewport_changed)(peer.data, viewport.as_ptr()) };
            }
        })),
        (2, true) => Some(element.layout_updated(move || {
            let Some(element) = weak.upgrade() else {
                return;
            };
            if let Some((peer, calls)) = managed(root(&element)) {
                // SAFETY: as above.
                unsafe { (calls.layout_updated)(peer.data) };
            }
        })),
        _ => return FERRO_INVALID_ARGUMENT,
    };
    hold(&object);
    let before = SUBSCRIPTIONS.with(|all| {
        let mut all = all.borrow_mut();
        let entry = all.entry(address_of(&object)).or_default();
        std::mem::replace(if event == 1 { &mut entry.viewport } else { &mut entry.layout_updated }, subscription)
    });
    drop(before);
    FERRO_OK
}

// ---- the trees ----------------------------------------------------------------------------------

// ---- the templates ------------------------------------------------------------------------------

/// A template of .NET: of a control, of data (`managed_content.rs`), or of the panel of an items control.
pub(crate) struct ManagedTemplate {
    pub(crate) data: *mut c_void,
    /// A data template that takes the control it built before, as it said when it was last asked.
    pub(crate) recycles: Cell<bool>,
}

impl Drop for ManagedTemplate {
    fn drop(&mut self) {
        // No control has it any more, and .NET has let go of it: its object is gone.
        crate::managed_released::reuse(self.data);
        let _ = TEMPLATES.try_with(|templates| templates.set(templates.get() - 1));
    }
}

/// The number that stands for the template a theme gives, in place of the handle of one.
const OF_THEME: i64 = -1;

/// The template of a handle of [`ferro_avalonia_template`].
pub(crate) fn template_numbered(handle: i64) -> Option<Rc<ManagedTemplate>> {
    if handle == 0 || handle == OF_THEME {
        return None;
    }
    ferroui_capi_base::opaque::get_rc(handle as FerroHandle).ok()
}

impl ITemplateWithParam<Ref<TemplatedControl>, Option<TemplateResult<Ref<Control>>>> for ManagedTemplate {
    fn build(&self, control: &Ref<TemplatedControl>) -> Option<TemplateResult<Ref<Control>>> {
        let (peer, calls) = managed(root(control))?;
        let scope = NameScopeRef::new(NameScope::new());
        let token = SCOPES.with(|scopes| {
            let mut scopes = scopes.borrow_mut();
            scopes.push(scope.clone());
            scopes.len() as i64
        });
        // SAFETY: .NET gave the function, the template and the object.
        let root = unsafe { (calls.build_template)(peer.data, self.data, token) };
        SCOPES.with(|scopes| scopes.borrow_mut().truncate(token as usize - 1));
        scope.0.complete();
        let child = control_of(root)?;
        set_template_child(self::root(control), address_of(self::root(&child)));
        Some(TemplateResult::new(child, scope))
    }
}

impl IControlTemplate for ManagedTemplate {}

impl ITemplate for ManagedTemplate {
    fn build(&self) -> BoxedValue {
        Rc::new(ITemplateOf::<Option<Ref<Panel>>>::build_typed(self))
    }
}

/// A template of .NET a control builds parts with that are not in its own tree, as a focus adorner: the object of .NET has them.
struct PartTemplate {
    template: Rc<ManagedTemplate>,
    owner: WeakRef<FerroObject>,
}

impl ITemplate for PartTemplate {
    fn build(&self) -> BoxedValue {
        Rc::new(self.build_typed())
    }
}

impl ITemplateOf<Option<Ref<Control>>> for PartTemplate {
    fn build_typed(&self) -> Option<Ref<Control>> {
        let owner = self.owner.upgrade()?;
        let (peer, calls) = managed(&owner)?;
        // SAFETY: .NET gave the function, the template and the object. There is no scope for the names.
        control_of(unsafe { (calls.build_template)(peer.data, self.template.data, 0) })
    }
}

/// A template of .NET for the parts of a control.
pub(crate) fn part_template(owner: &FerroObject, template: Rc<ManagedTemplate>) -> Rc<dyn ITemplateOf<Option<Ref<Control>>>> {
    Rc::new(PartTemplate { template, owner: owner.to_ref().downgrade() })
}

impl ITemplateOf<Option<Ref<Panel>>> for ManagedTemplate {
    fn build_typed(&self) -> Option<Ref<Panel>> {
        // SAFETY: as above.
        object_of(unsafe { (callbacks()?.build_panel)(self.data) })?.cast::<Panel>()
    }
}

/// A handle of a template of .NET, whose weak `GCHandle` is `data`: for [`ferro_avalonia_set_template`] until .NET releases it. The controls
/// that have the template then keep it, and the weak handle is used again when none does. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_template(data: *mut c_void) -> FerroHandle {
    TEMPLATES.with(|templates| templates.set(templates.get() + 1));
    ferroui_capi_base::opaque::insert_rc(Rc::new(ManagedTemplate { data, recycles: Cell::new(false) }))
}

/// The transform a shape draws its geometry with, for its size and its stretch. UI thread only.
///
/// # Safety
/// `out` has six values.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_shape_transform(handle: FerroHandle, out: *mut f64) -> FerroStatus {
    if out.is_null() {
        return FERRO_NULL_POINTER;
    }
    let Some(shape) = object_of(handle).and_then(|object| object.cast::<Shape>()) else {
        return FERRO_BAD_HANDLE;
    };
    status_of(|| {
        let own = shape.defining_geometry();
        let drawn = shape.rendered_geometry();
        let same = matches!((&own, &drawn), (Some(own), Some(drawn)) if std::ptr::eq(root(own), root(drawn)));
        let transform = if same { None } else { drawn.and_then(|geometry| geometry.transform()) };
        let m = transform.map_or(Matrix::IDENTITY, |transform| transform.value());
        // SAFETY: the caller's.
        unsafe { out.cast::<[f64; 6]>().write([m.m11, m.m12, m.m21, m.m22, m.m31, m.m32]) };
    })
}

/// Sets the template of a templated control (`kind` 0) or of the panel of an items control (`kind` 1):
/// the handle of one, 0 for none, -1 for the one its theme gives it. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_set_template(handle: FerroHandle, kind: i32, template: i64) -> FerroStatus {
    let Some(object) = object_of(handle) else {
        return FERRO_BAD_HANDLE;
    };
    let managed = template_numbered(template);
    if managed.is_none() && !matches!(template, 0 | OF_THEME) {
        return FERRO_INVALID_ARGUMENT;
    }
    if kind == 0 {
        let Some(control) = object.cast::<TemplatedControl>() else {
            return FERRO_TYPE_MISMATCH;
        };
        return status_of(|| {
            if template == OF_THEME {
                control.clear_value(TemplatedControl::template_property());
            } else {
                control.set_template(managed.map(|template| template as Rc<dyn IControlTemplate>));
            }
        });
    }
    if let Some(presenter) = object.cast::<ItemsPresenter>() {
        return status_of(|| match managed {
            Some(template) => presenter.set_items_panel(template),
            None => presenter.clear_value(ItemsPresenter::items_panel_property()),
        });
    }
    let Some(control) = object.cast::<ItemsControl>() else {
        return FERRO_TYPE_MISMATCH;
    };
    status_of(|| match managed {
        Some(template) => control.set_items_panel(template),
        None => control.clear_value(ItemsControl::items_panel_property()),
    })
}

/// Registers the names of a template of .NET in the name scope it is built in (`scope`, as `build_template` was given it). The names are
/// UTF-8, one after the other, each as long as `lengths` says. UI thread only.
///
/// # Safety
/// `lengths` and `elements`, the addresses of objects, have `count` entries, and `names` the bytes of all.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_scope_fill(scope: i64, names: *const u8, lengths: *const i32, elements: *const *const c_void, count: i32) -> FerroStatus {
    let scope = SCOPES.with(|scopes| usize::try_from(scope - 1).ok().and_then(|at| scopes.borrow().get(at).cloned()));
    let Some(scope) = scope else {
        return FERRO_INVALID_ARGUMENT;
    };
    let (mut names, mut status) = (names, FERRO_OK);
    for at in 0..count as usize {
        // SAFETY: the caller's.
        let (name, element) = unsafe {
            let length = *lengths.add(at) as usize;
            let name = std::slice::from_raw_parts(names, length);
            names = names.add(length);
            (name, (*(*elements.add(at)).cast::<FerroObject>()).to_ref())
        };
        if !std::str::from_utf8(name).is_ok_and(|name| scope.0.try_register(name, element).is_ok()) {
            status = FERRO_INVALID_ARGUMENT;
        }
    }
    status
}

// ---- the items ----------------------------------------------------------------------------------

/// An item of .NET in the items of an items control. What the item is, .NET knows by its index: the
/// token only tells two of them apart.
#[derive(Clone, Debug, PartialEq)]
pub struct ManagedItem {
    id: i64,
    /// The address of the items control.
    owner: usize,
}

ferroui_base::styled_value!(ManagedItem);

impl ManagedItem {
    /// The .NET object of the items control, or null.
    pub(crate) fn owner_data(&self) -> *mut c_void {
        self.owner_peer().map_or(std::ptr::null_mut(), |peer| peer.data)
    }

    fn owner_peer(&self) -> Option<Peer> {
        let number = OWNERS.with(|owners| owners.borrow().get(&self.owner).copied())?;
        numbered(number).map(Peer::of)
    }

    /// The .NET object of the items control, and the index of the item in it now, -1 where it is not among the items.
    fn place(&self) -> Option<(Peer, &'static ManagedCallbacks, i32)> {
        Some((self.owner_peer()?, callbacks()?, self.index().unwrap_or(-1)))
    }

    /// The element the item is.
    fn element(&self) -> Option<Ref<FerroObject>> {
        let (peer, calls, index) = self.place().filter(|place| place.2 >= 0)?;
        // SAFETY: .NET gave the function and the data.
        control_of(unsafe { (calls.item_control)(peer.data, index) }).map(Ref::upcast)
    }

    /// The index of the item now. Items are asked for one after another, so it is looked for beside the last one first.
    pub(crate) fn index(&self) -> Option<i32> {
        let items = items_of(self.owner)?;
        let items = items.snapshot();
        let last = LAST_PLACE.with(Cell::get);
        let near = items.get(last).and_then(|known| usize::try_from(last as i64 + self.id - known.id).ok());
        let is_here = |at: &usize| items.get(*at).is_some_and(|item| item.id == self.id);
        let index = near.filter(is_here).or_else(|| items.iter().position(|item| item.id == self.id))?;
        LAST_PLACE.with(|place| place.set(index));
        i32::try_from(index).ok()
    }

    /// The index of the item, or `-1 - n` for the `n`-th of those that leave the items with the change that is being told.
    pub(crate) fn place_now(&self) -> Option<i32> {
        let leaving = LEAVING.with(|all| {
            let all = all.borrow();
            let leaving = all.get(&self.owner)?;
            // Those that came together have their numbers in order.
            let near = usize::try_from(self.id - leaving.first()?.id).ok().filter(|at| leaving.get(*at).is_some_and(|item| item.id == self.id));
            near.or_else(|| leaving.iter().position(|item| item.id == self.id))
        });
        match leaving {
            Some(place) => i32::try_from(place).ok().map(|place| -1 - place),
            None => self.index(),
        }
    }
}

/// The text of the item, where FerroUI shows one itself (the box of a combo box, the search by typing).
impl std::fmt::Display for ManagedItem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Some((peer, calls, index)) = self.place() else { return Ok(()) };
        let mut text = vec![0_u8; 256];
        loop {
            // SAFETY: .NET gave the function and the data; it writes no more than the bytes it is told of.
            let length = unsafe { (calls.item_text)(peer.data, index, text.as_mut_ptr(), text.len() as i32) };
            let length = usize::try_from(length).unwrap_or(0);
            if length <= text.len() {
                return f.write_str(&String::from_utf8_lossy(&text[..length]));
            }
            text.resize(length, 0);
        }
    }
}

/// The item template of an items control of .NET: what shows an item outside of its container.
struct ManagedItemTemplate {
    /// The one for the box of a combo box, which is asked for with -2 less the index.
    is_of_box: bool,
}

impl ITemplateWithParam<Option<BoxedValue>, Option<Ref<Control>>> for ManagedItemTemplate {
    fn build(&self, data: &Option<BoxedValue>) -> Option<Ref<Control>> {
        let (peer, calls, index) = data.as_ref()?.downcast_ref::<ManagedItem>()?.place().filter(|place| place.2 >= 0)?;
        // SAFETY: .NET gave the function and the data.
        control_of(unsafe { (calls.build_item)(peer.data, if self.is_of_box { -2 - index } else { index }) })
    }
}

impl IDataTemplate for ManagedItemTemplate {
    fn match_(&self, data: Option<&BoxedValue>) -> bool {
        data.is_some_and(|data| data.is::<ManagedItem>())
    }
}

/// Whether the items of an items control have a template of .NET. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_items_templated(handle: FerroHandle, templated: bool) -> FerroStatus {
    let template = templated.then(|| Rc::new(ManagedItemTemplate { is_of_box: false }) as Rc<dyn IDataTemplate>);
    let Some(object) = object_of(handle) else {
        return FERRO_BAD_HANDLE;
    };
    if let Some(control) = object.downcast_ref::<ItemsControl>() {
        status_of(|| control.set_item_template(template))
    } else if let Some(control) = object.downcast_ref::<AutoCompleteBox>() {
        status_of(|| control.set_item_template(template))
    } else {
        FERRO_TYPE_MISMATCH
    }
}

/// Whether the box of a combo box has a template of .NET of its own. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_box_templated(handle: FerroHandle, templated: bool) -> FerroStatus {
    let Some(control) = object_of(handle).and_then(|object| object.cast::<ComboBox>()) else {
        return FERRO_TYPE_MISMATCH;
    };
    status_of(|| control.set_selection_box_item_template(templated.then(|| Rc::new(ManagedItemTemplate { is_of_box: true }) as Rc<dyn IDataTemplate>)))
}

ferroui_base::ferro_thread_local! {
    /// The numbers of the records of those with items, as long as .NET holds them.
    static OWNERS: RefCell<Addresses<u32>> = RefCell::new(Addresses::default());
    static ITEMS: RefCell<Addresses<Rc<FerroList<ManagedItem>>>> = RefCell::new(Addresses::default());
    /// The items that leave with the change .NET tells now, by their owner.
    static LEAVING: RefCell<Addresses<Vec<ManagedItem>>> = RefCell::new(Addresses::default());
    static NEXT_ITEM: Cell<i64> = const { Cell::new(0) };
    /// The places of the items .NET wants to be selected when a control gets its items.
    static WANTED: RefCell<Vec<i32>> = const { RefCell::new(Vec::new()) };
    /// Where the item was that was looked for last.
    static LAST_PLACE: Cell<usize> = const { Cell::new(0) };
}

/// The key of the items of a control: its address.
pub(crate) fn owner_of(object: &FerroObject) -> usize {
    let address = address_of(object);
    hold(object);
    OWNERS.with(|owners| owners.borrow_mut().insert(address, object.record_number()));
    address
}

/// The items of a control, by its address.
pub(crate) fn items_of(owner: usize) -> Option<Rc<FerroList<ManagedItem>>> {
    ITEMS.with(|items| items.borrow().get(&owner).cloned())
}

fn while_leaving(owner: usize, leaving: Vec<ManagedItem>, change: impl FnOnce()) {
    struct End(usize);
    impl Drop for End {
        fn drop(&mut self) {
            LEAVING.with(|all| all.borrow_mut().remove(&self.0));
        }
    }
    LEAVING.with(|all| all.borrow_mut().insert(owner, leaving));
    let _end = End(owner);
    change();
}

pub(crate) fn new_items(owner: usize, count: usize) -> Vec<ManagedItem> {
    let first = NEXT_ITEM.with(|next| next.replace(next.get() + count as i64));
    if first == 0 {
        ferroui_base::data::core::ValueTypes::register_display::<ManagedItem>();
        // An item that is an element is seen as that: its content, and whether it is enabled.
        ferroui_base::data::core::ValueTypes::register_interface_object::<ManagedItem>(ManagedItem::element);
    }
    (0..count as i64).map(|offset| ManagedItem { id: first + offset, owner }).collect()
}

/// Tells an items control, or a box that completes what is typed, how the items of .NET changed. `change` is 0 (added at `index`), 1 (removed
/// from `index`), 2 (replaced at `index`), 3 (moved from `index` to `target`) 4 (all new) or 5 (another list; with a count of -1
/// there are no items to select from). UI thread
/// only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_items_changed(
    handle: FerroHandle,
    change: i32,
    index: i32,
    count: i32,
    target: i32,
) -> FerroStatus {
    let Some(object) = object_of(handle).filter(|object| object.is::<ItemsControl>() || object.is::<AutoCompleteBox>()) else {
        return FERRO_TYPE_MISMATCH;
    };
    let key = owner_of(&object);
    if change != 5 && items_of(key).is_some() {
        return change_list(key, (change, index, count, target));
    }
    status_of(|| {
        // Without a count there are no items to select from yet.
        let items = usize::try_from(count).ok().map(|count| Rc::new(FerroList::from_items(new_items(key, count))));
        ITEMS.with(|all| match &items {
            Some(items) => drop(all.borrow_mut().insert(key, items.clone())),
            None => drop(all.borrow_mut().remove(&key)),
        });
        let source = items.map(ItemsSource::from);
        if let Some(control) = object.downcast_ref::<SelectingItemsControl>() {
            crate::managed_selection::select_wanted(control);
        }
        if let Some(control) = object.downcast_ref::<ItemsControl>() {
            control.set_items_source(source);
        } else if let Some(control) = object.downcast_ref::<AutoCompleteBox>() {
            control.set_items_source(source);
        }
    })
}

/// Which items a control is to select as soon as its selection has the items it gets next: their places, -1 for one that is none of them. UI
/// thread only.
///
/// # Safety
/// `places` has `count` numbers.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_selection_wants(places: *const i32, count: i32) {
    let places = match usize::try_from(count) {
        // SAFETY: the caller's.
        Ok(count) if count > 0 && !places.is_null() => unsafe { std::slice::from_raw_parts(places, count) }.to_vec(),
        _ => Vec::new(),
    };
    WANTED.with(|wanted| wanted.replace(places));
}

/// Those items, once.
pub(crate) fn wanted_items(owner: usize) -> Option<Vec<ManagedItem>> {
    let places = WANTED.with(RefCell::take);
    let items = items_of(owner).filter(|_| !places.is_empty())?;
    let items = items.snapshot();
    Some(places.iter().map(|place| usize::try_from(*place).ok().and_then(|place| items.get(place).cloned()).unwrap_or(ManagedItem { id: -1, owner })).collect())
}

/// Changes the items of a control as [`ferro_avalonia_items_changed`] says it.
fn change_list(owner: usize, (change, index, count, target): (i32, i32, i32, i32)) -> FerroStatus {
    let (Ok(at), Ok(count)) = (usize::try_from(index.max(0)), usize::try_from(count)) else {
        return FERRO_INVALID_ARGUMENT;
    };
    let Some(items) = items_of(owner) else {
        return FERRO_NOT_FOUND;
    };
    status_of(|| {
        let held = items.count();
        let leaving = match change {
            1 | 2 if at < held => items.snapshot()[at..held.min(at + count)].to_vec(),
            _ => Vec::new(),
        };
        while_leaving(owner, leaving, || match change {
            0 => items.insert_range(at.min(held), new_items(owner, count)),
            1 if at < held => items.remove_range(at, count.min(held - at)),
            2 => {
                for (offset, item) in new_items(owner, count).into_iter().enumerate() {
                    if at + offset < held {
                        items.set(at + offset, item);
                    }
                }
            }
            3 if at + count <= held => items.move_range(at, count, usize::try_from(target).unwrap_or(0)),
            4 => drop(items.replace_all(new_items(owner, count))),
            _ => {}
        });
    })
}

/// The container of an item of an items control, or the index of a container (`container` not 0, the
/// index in `out_index`). A handle .NET releases. UI thread only.
///
/// # Safety
/// `out_index` is null or has one value.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_items_container(
    handle: FerroHandle,
    index: i32,
    container: FerroHandle,
    out_index: *mut i32,
) -> FerroHandle {
    let Some(control) = object_of(handle).and_then(|object| object.cast::<ItemsControl>()) else {
        return 0;
    };
    if container != 0 {
        if let (Some(container), false) = (control_of(container), out_index.is_null()) {
            // SAFETY: the caller's.
            unsafe { *out_index = control.index_from_container(&container) };
        }
        return 0;
    }
    control.container_from_index(index).and_then(|container| handle_of(container.upcast())).unwrap_or(0)
}

/// Brings item `index` of an items control into view. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_items_scroll_into_view(handle: FerroHandle, index: i32) -> FerroStatus {
    let Some(control) = object_of(handle).and_then(|object| object.cast::<ItemsControl>()) else {
        return FERRO_TYPE_MISMATCH;
    };
    status_of(|| control.scroll_into_view(index))
}

// ---- what .NET reads back -----------------------------------------------------------------------

/// The offset, the extent and the viewport of a scroll viewer or of its presenter: `out` has six values.
/// UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_scroll_info(handle: FerroHandle, out: *mut f64) -> FerroStatus {
    let _leaf = leaf();
    if out.is_null() {
        return FERRO_NULL_POINTER;
    }
    let Some(object) = object_of(handle) else {
        return FERRO_BAD_HANDLE;
    };
    let (offset, extent, viewport) = if let Some(viewer) = object.downcast_ref::<ScrollViewer>() {
        (viewer.offset(), viewer.extent(), viewer.viewport())
    } else if let Some(presenter) = object.downcast_ref::<ScrollContentPresenter>() {
        (presenter.offset(), presenter.extent(), presenter.viewport())
    } else {
        return FERRO_TYPE_MISMATCH;
    };
    let values = [offset.x, offset.y, extent.width, extent.height, viewport.width, viewport.height];
    // SAFETY: the caller's.
    unsafe { std::ptr::copy_nonoverlapping(values.as_ptr(), out, values.len()) };
    FERRO_OK
}

/// The elements with subscriptions, the templates and the lists of items that are alive.
pub(crate) fn alive() -> (usize, usize, usize) {
    (SUBSCRIPTIONS.with(|all| all.borrow().len()), TEMPLATES.with(Cell::get), ITEMS.with(|all| all.borrow().len()))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use ferroui_capi::{ferro_create, ferro_init, ferro_retain, ferro_type_id};

    /// An object of a class of .NET, as `ferro_avalonia_make` gives it.
    pub(crate) struct Element {
        pub(crate) object: Ref<FerroObject>,
        pub(crate) data: usize,
        handle: FerroHandle,
    }

    impl Element {
        pub(crate) fn at(&self) -> *const FerroObject {
            &*self.object
        }

        /// .NET lets go of it. The object lives on as long as this has it.
        pub(crate) fn release(&self) {
            // SAFETY: one handle and its object.
            assert_eq!(unsafe { crate::ferro_avalonia_batch_release(&self.handle, &(self.data as *mut c_void), 1) }, 1);
        }
    }

    impl Made {
        pub(crate) fn handle(&self) -> FerroHandle {
            self.handle
        }

        /// What .NET does with one: its object is known by `data` from then on.
        pub(crate) fn take(&self, data: *mut c_void) {
            // SAFETY: a record lives as long as the process.
            unsafe { (*self.record).data.set(data) };
        }
    }

    /// The type of the class of FerroUI with a name.
    pub(crate) fn type_named(name: &str) -> *const TypeInfo {
        // SAFETY: the name has its length.
        ferro_avalonia_type(unsafe { ferro_type_id(name.as_ptr().cast(), name.len() as i64) })
    }

    /// A class of .NET that derives from the one of FerroUI named `base`, and whose objects override the members of `hooks`.
    pub(crate) fn class(base: &str, hooks: u32) -> *const TypeInfo {
        let name = format!("Net{base}{hooks}");
        // SAFETY: the name has its length, and the types are those this module gave.
        unsafe {
            let class = ferro_avalonia_class(name.as_ptr(), name.len() as i32, type_named(base));
            ferro_avalonia_class_hooks(class, hooks);
            class
        }
    }

    /// An object of a class of .NET. No two have the same number for the object of .NET.
    pub(crate) fn make(class: *const TypeInfo) -> Element {
        ferroui_base::ferro_thread_local! { static NEXT: Cell<usize> = const { Cell::new(1 << 20) }; }
        let mut made = std::mem::MaybeUninit::<Made>::uninit();
        let data = NEXT.with(|next| next.replace(next.get() + 8));
        // SAFETY: there is room for one, which is written, and its handle keeps the object.
        unsafe {
            assert_eq!(ferro_avalonia_make(class, 1, made.as_mut_ptr()), 1);
            let made = made.assume_init();
            (*made.record).data.set(data as *mut c_void);
            Element { object: (*made.object).to_ref(), data, handle: made.handle }
        }
    }

    /// An object FerroUI made, and .NET does not know.
    pub(crate) fn of_ferro(name: &str) -> Ref<FerroObject> {
        // SAFETY: a type this module gave.
        unsafe { &*type_named(name) }.create_instance().unwrap()
    }

    /// Called by the test of what needs the UI thread.
    pub(crate) fn the_second_object_of_an_element_stays_when_the_first_is_released() {
        assert_eq!(ferro_init(), FERRO_OK);
        // SAFETY: the name has its length.
        let element = ferro_create(unsafe { ferro_type_id(c"Border".as_ptr(), 6) });
        let (first, second) = (8 as *mut c_void, 16 as *mut c_void);
        assert_eq!(ferro_avalonia_managed_attach(element, first, 0), FERRO_OK);
        assert_eq!(ferro_retain(element), FERRO_OK);
        // The first object is gone, and .NET asks for the element again before the release of the first is drained.
        assert_eq!(ferro_avalonia_managed_attach(element, second, 0), FERRO_OK);
        // SAFETY: one handle and its object.
        assert_eq!(unsafe { crate::ferro_avalonia_batch_release(&element, &first, 1) }, 1);
        assert_eq!(ferro_avalonia_managed_data(element), second);
        let object = object_of(element).unwrap();
        // SAFETY: as above.
        assert_eq!(unsafe { crate::ferro_avalonia_batch_release(&element, &second, 1) }, 1);
        assert!(record_of(&object).is_none());
    }
}
