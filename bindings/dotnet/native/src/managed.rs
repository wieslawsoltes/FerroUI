//! The managed half of an element: what lets a .NET class derive from any FerroUI control.
//!
//! The element stays the FerroUI control it is. Where its .NET class overrides a member of the layout,
//! of the drawing, of the template or of the items, the element gets a copy of the virtual table of its
//! class in which that slot calls .NET ([`ferro_dotnet_managed_attach`]). A `base.` call of the .NET
//! override runs the slot of the original table ([`ferro_dotnet_base_measure`] and its neighbours).
//! There is one layout, the one of `ferroui-base`: .NET asks it to measure and to arrange, and reads
//! the sizes it found.
//!
//! The .NET object owns its element (it holds a handle of it) and the element knows the object by the
//! weak `GCHandle` given here, so that neither keeps the other alive. The peer is forgotten when .NET
//! releases the handle ([`forget`]); an element that outlives its object behaves as its class does.

pub use crate::managed_calls::*;
use crate::class_parts::ClassPart;
use crate::custom_draw::run_managed_render;
use crate::managed_object::{Form, ManagedObject};
use crate::managed_media::slice;
use crate::managed_resources::ValueForm;
use crate::managed_selection::ManagedSelection;
use crate::managed_trees::{tell, DATA_CONTEXT_BEGINS, DATA_CONTEXT_ENDS};
use crate::records::{give_record, give_records, hold, hold_from_before, numbered, record_of, take_from, Record};
use ferroui_base::collections::FerroList;
use ferroui_base::controls::{NameScope, NameScopeRef};
use ferroui_base::input::InputElement;
use ferroui_base::language_binding::{watched_when_made, Marks};
use ferroui_base::layout::{Layoutable, MeasureHold};
use ferroui_base::media::{DrawingContext, Geometry};
use ferroui_base::reactive::Subscription;
use ferroui_base::styling::{ITemplate, SetterValue};
use ferroui_base::{refusal, BoxedValue, ChangeHandlerLayer, FerroObject, FerroObjectVTable, FerroProperty, InheritedReaction, InheritedReactions, ObjectType, Rect, Ref, Size, StyledElement, TypeIdentity, TypeInfo, Upcast, Visual, WeakRef};
use ferroui_capi::{
    call, handle_of, object_of, shim, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE,
    FERRO_NULL_POINTER, FERRO_OK, FERRO_TYPE_MISMATCH,
};
use ferroui_controls::automation::peers::AutomationPeer;
use ferroui_controls::chrome::{IWindowDrawnDecorationsTemplate, WindowDrawnDecorationsContent};
use ferroui_controls::generators::RecycleKey;
use ferroui_controls::language_binding::is_reused;
use ferroui_controls::shapes::Shape;
use ferroui_controls::presenters::ContentPresenter;
use ferroui_controls::primitives::{Popup, PopupFlyoutBase, SelectingItemsControl, TemplateAppliedEventArgs, TemplatedControl};
use ferroui_controls::templates::{IControlTemplate, IDataTemplate, ITemplateOf, ITemplateWithParam, TemplateResult};
use ferroui_controls::{Application, Control, ItemsControl, ItemsSource, Panel, TopLevel, TreeView, TreeViewItem, VirtualizingPanel, Window};
use std::any::{Any, TypeId};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::ffi::{c_char, c_void};
use std::mem::MaybeUninit;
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
            is_known: record.is_known(),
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
    /// Whether its objects need something beyond the table ([`connect`]).
    connects: bool,
    /// Its objects have the handlers that stay with them.
    is_connected: bool,
    /// What [`connect`] finds for the class, once it was asked.
    parts: OnceCell<Vec<&'static ClassPart>>,
    /// The number of the type of its objects, 0 until somebody asked ([`number_of`]).
    number: Cell<i64>,
}

/// The bit beside those of `HOOK_…` for a table with [`PatchedHead::is_connected`].
const CONNECTED: u32 = 1 << 31;

/// Its lower half on 32 bits.
const MAGIC: usize = 0x4645_5252_4f4d_4754_u64 as usize;

#[derive(Default)]
struct Subscriptions {
    viewport: Option<Subscription>,
    layout_updated: Option<Subscription>,
    peer: Option<Subscription>,
    /// The events .NET hears, by their numbers in `members`.
    signals: Vec<(i32, Subscription)>,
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
        self.0 = (self.0 ^ value as u64 >> 4).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
    fn write_u32(&mut self, value: u32) {
        self.write_usize((value as usize) << 4);
    }
}

pub(crate) type Addresses<T> = HashMap<usize, T, std::hash::BuildHasherDefault<AddressHasher>>;

ferroui_base::ferro_thread_local! {
    static SUBSCRIPTIONS: RefCell<Addresses<Subscriptions>> = RefCell::new(Addresses::default());
    static TABLES: RefCell<HashMap<(usize, usize, u32), &'static PatchedHead, std::hash::BuildHasherDefault<AddressHasher>>> = RefCell::default();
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

#[cfg(any(test, debug_assertions))]
thread_local! {
    static LEAVES: Cell<usize> = const { Cell::new(0) };
}

#[cfg(any(test, debug_assertions))]
impl Drop for Leaf {
    fn drop(&mut self) {
        LEAVES.with(|running| running.set(running.get() - 1));
    }
}

/// A leaf runs: a function that reads, calls nobody and waits for nobody, so that .NET calls it without telling its collector. The generator
/// of the imports knows a leaf by this call at its start. `scripts/dotnet_leaves.py` looks at all it reaches in the source, and a build with
/// debug assertions ends where one gets at the functions of .NET ([`for_call`]).
#[inline(always)]
pub(crate) fn leaf() -> Leaf {
    #[cfg(any(test, debug_assertions))]
    LEAVES.with(|running| running.set(running.get() + 1));
    Leaf
}

/// The functions of .NET, as they were given, for who calls one of them now. The process of .NET would end where a leaf runs, without a word of
/// which: a build with debug assertions says it here. Every table of functions of .NET is read through this.
#[inline(always)]
pub(crate) fn for_call<T>(functions: T) -> T {
    #[cfg(any(test, debug_assertions))]
    LEAVES.with(|running| assert_eq!(running.get(), 0, "a function .NET calls as a leaf calls .NET"));
    functions
}

/// Whether the operating system is tearing down dynamic libraries during process exit, when the .NET runtime has already destroyed its thread state.
#[inline]
pub(crate) fn is_process_exiting() -> bool {
    #[cfg(windows)]
    {
        #[link(name = "ntdll")]
        extern "system" {
            fn RtlDllShutdownInProgress() -> u8;
        }
        // SAFETY: `RtlDllShutdownInProgress` is a thread-safe query with no preconditions.
        unsafe { RtlDllShutdownInProgress() != 0 }
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[inline]
pub(crate) fn callbacks() -> Option<&'static ManagedCallbacks> {
    for_call(crate::store::tls().callbacks.get())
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
    if head_of(this.upcast()).is_some() { original_table(this) } else { FerroObject::vtable_of(this) }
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

/// What is before the table of an object, for one this module made. Its address says so: the table stays when .NET lets go of the object, whose
/// record says nothing then.
fn head_of(object: &FerroObject) -> Option<&'static PatchedHead> {
    let table = std::ptr::from_ref(FerroObject::vtable_of::<FerroObject>(object));
    let is_patched = REGIONS.iter().map(|region| region.load(Ordering::Relaxed)).take_while(|start| *start != 0).any(|start| (table as usize).wrapping_sub(start) < REGION);
    // SAFETY: a table of this module follows its head, and stays as long as the process.
    is_patched.then(|| unsafe { &*table.cast::<PatchedHead>().sub(1) })
}

/// The number of the type of an object, as `ferro_type_of` gives it for its handle: it is asked once for each table.
pub(crate) fn number_of(object: &FerroObject, handle: FerroHandle) -> i64 {
    let Some(number) = head_of(object).map(|head| &head.number) else { return ferroui_capi::ferro_type_of(handle) };
    if number.get() == 0 {
        number.set(ferroui_capi::ferro_type_of(handle));
    }
    number.get()
}

/// The tables lie in regions of their own that are never given back: where each starts, 0 for none.
static REGIONS: [AtomicUsize; 1024] = [const { AtomicUsize::new(0) }; 1024];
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
static MANAGED: &str = "dotnet";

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

pub(crate) fn arrange_core_slot(this: &Layoutable, rect: Rect) {
    let visual: &Visual = this.upcast();
    let before = visual.bounds();
    (original_table(this).cold.arrange_core)(this, rect);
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
    (original_table(this).cold.on_measure_invalidated)(this);
    if let Some((peer, calls)) = managed(this.upcast()) {
        // SAFETY: as in `measure_slot`.
        unsafe { (calls.measure_invalidated)(peer.data) };
    }
}

fn data_context_begin_slot(this: &StyledElement) {
    (original_table(this).cold.on_data_context_begin_update)(this);
    tell_data_context(this, DATA_CONTEXT_BEGINS);
}

fn data_context_end_slot(this: &StyledElement) {
    (original_table(this).cold.on_data_context_end_update)(this);
    tell_data_context(this, DATA_CONTEXT_ENDS);
}

fn tell_data_context(this: &StyledElement, what: i32) {
    // The data context of FerroUI gets the same value, in an update of its own.
    let property = crate::store::tls().data_context_of_net.get();
    if property.is_some_and(|property| ferroui_base::language_binding::is_updating_data_context(this, property)) {
        tell(this.upcast(), what, [std::ptr::null(); 3]);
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
    (original_table(this).cold.apply_template)(this);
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
pub(crate) fn control_of(handle: FerroHandle) -> Option<Ref<Control>> {
    object_of(handle)?.cast::<Control>()
}

/// Where a container is, for a call: .NET has its object there.
fn place_of(container: &Ref<Control>) -> *const c_void {
    std::ptr::from_ref::<FerroObject>((**container).upcast()).cast()
}

/// .NET is asked only for a class of an application that says it itself (`HOOK_CONTAINERS`). An item that is its own container needs none, as in the
/// original: its panel keeps it, and hides it while it is not seen.
fn needs_container_slot(this: &ItemsControl, item: &Option<BoxedValue>, index: i32) -> (bool, Option<RecycleKey>) {
    let Some((peer, calls)) = managed(this.upcast()).filter(|(peer, _)| peer.hooks & HOOK_CONTAINERS != 0) else {
        return (original_table(this).needs_container_override)(this, item, index);
    };
    let mut key = 0_i64;
    // SAFETY: as in `measure_slot`.
    let needs = unsafe { (calls.needs_container)(peer.data, index, &mut key) };
    if needs {
        return (true, (key != 0).then_some(RecycleKey::Id(key as u64)));
    }
    if item.as_ref().and_then(Control::from_boxed).is_none() {
        ferroui_base::refuse!(State, return (true, None), "An item that is its own container must be a control.");
    }
    (false, None)
}

fn create_container_slot(
    this: &ItemsControl,
    item: &Option<BoxedValue>,
    index: i32,
    recycle_key: Option<RecycleKey>,
) -> Ref<Control> {
    if let Some((peer, calls)) = managed(this.upcast()) {
        // SAFETY: as in `measure_slot`.
        if let Some(control) = control_of(unsafe { (calls.create_container)(peer.data, index) }) {
            return control;
        }
        return ContentPresenter::new().upcast();
    }
    (original_table(this).create_container_for_item_override)(this, item, index, recycle_key)
}

/// What .NET answers for an item: the length of the text it is, or one of these.
const IS_OBJECT: i32 = -1;
/// There is none.
const IS_NONE: i32 = -2;
/// .NET has given the container what it shows, as a class of an application does it, or for an element.
const IS_GIVEN: i32 = -3;

/// .NET keeps the item for the container and says what it is, and FerroUI gives it to the container (`managed_content::give_item`). A class of an
/// application that does it itself calls the one of FerroUI from there (`ferro_dotnet_prepare_container`).
fn prepare_container_slot(this: &ItemsControl, container: &Ref<Control>, item: &Option<BoxedValue>, index: i32) {
    let Some((peer, calls)) = managed(this.upcast()) else {
        return (original_table(this).prepare_container_for_item_override)(this, container, item, index);
    };
    let (mut form, mut text) = (Form::default(), [0_u8; 256]);
    // SAFETY: as in `measure_slot`; .NET writes no more than the bytes it is told of.
    let answer = unsafe { (calls.prepare_container)(peer.data, place_of(container), index, &mut form, text.as_mut_ptr(), text.len() as i32) };
    let text = match answer {
        IS_GIVEN => return,
        IS_OBJECT | IS_NONE => None,
        length => Some(text.get(..length as usize)),
    };
    crate::managed_content::give_item(this, container, (answer != IS_NONE).then_some(form), text, index);
}

fn container_prepared_slot(this: &ItemsControl, container: &Ref<Control>, item: &Option<BoxedValue>, index: i32) {
    // A row of a tree passes this on to its tree, which selects the rows below it that are marked. The tree of .NET is not told by that: it would look
    // for the item among its own.
    let object: &FerroObject = this.upcast();
    match object.downcast_ref::<TreeViewItem>().map(|row| row.find_logical_ancestor_of_type::<TreeView>(false)) {
        None => (original_table(this).container_for_item_prepared_override)(this, container, item, index),
        Some(Some(tree)) => (original::<ItemsControl>(&tree).container_for_item_prepared_override)(&tree, container, item, index),
        Some(None) => {}
    }
    if let Some((peer, calls)) = managed(this.upcast()).filter(|(peer, _)| peer.hooks & HOOK_PREPARED != 0) {
        // SAFETY: as in `measure_slot`.
        unsafe { (calls.container_prepared)(peer.data, place_of(container), index) };
    }
}

/// Tells .NET whose items a panel shows that makes only the containers that are seen.
pub(crate) fn panel_hosted_slot(this: &VirtualizingPanel, before: Option<&Ref<ItemsControl>>) {
    (original_table(this).on_items_control_changed)(this, before);
    if let Some((peer, calls)) = managed(this.upcast()) {
        // SAFETY: as in `measure_slot`; the caller has the control through the call.
        unsafe { (calls.panel_hosted)(peer.data, before.map_or(std::ptr::null(), |before| std::ptr::from_ref::<FerroObject>((**before).upcast()).cast())) };
    }
}

fn container_index_changed_slot(this: &ItemsControl, container: &Ref<Control>, old_index: i32, new_index: i32) {
    (original_table(this).container_index_changed_override)(this, container, old_index, new_index);
    if let Some((peer, calls)) = managed(this.upcast()).filter(|(peer, _)| peer.hooks & HOOK_PREPARED != 0) {
        // SAFETY: as in `measure_slot`.
        unsafe { (calls.container_index_changed)(peer.data, place_of(container), old_index, new_index) };
    }
}

/// .NET hears of a container that is not used again, which it keeps no longer, and of others where somebody there does something with them.
fn clear_container_slot(this: &ItemsControl, container: &Ref<Control>) {
    let is_reused = is_reused(container);
    match managed(this.upcast()).filter(|(peer, _)| !is_reused || peer.hooks & (HOOK_CONTAINERS | HOOK_PREPARED) != 0) {
        // SAFETY: as in `measure_slot`.
        Some((peer, calls)) => unsafe { (calls.clear_container)(peer.data, place_of(container), is_reused) },
        None => (original_table(this).clear_container_for_item_override)(this, container),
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

/// Has .NET take part in the containers of an items control.
///
/// # Safety
/// `table` is the table of an items control.
pub(crate) unsafe fn patch_items(table: *mut u8, hooks: u32) {
    if hooks & HOOK_ITEMS == 0 {
        return;
    }
    crate::managed_selection::listen();
    // SAFETY: the caller's.
    let items = unsafe { &mut *(table as *mut ItemsTable) };
    items.needs_container_override = needs_container_slot;
    items.create_container_for_item_override = create_container_slot;
    items.prepare_container_for_item_override = prepare_container_slot;
    items.container_for_item_prepared_override = container_prepared_slot;
    items.container_index_changed_override = container_index_changed_slot;
    items.clear_container_for_item_override = clear_container_slot;
}

/// Has .NET make the presenter of a flyout.
///
/// # Safety
/// `table` is the table of a flyout.
pub(crate) unsafe fn patch_flyout(table: *mut u8, hooks: u32) {
    if hooks & HOOK_TEMPLATE != 0 {
        // SAFETY: the caller's.
        unsafe { (*(table as *mut <PopupFlyoutBase as ObjectType>::VTable)).create_presenter = create_presenter_slot };
    }
}

/// Has .NET make the geometry of a shape.
///
/// # Safety
/// `table` is the table of a shape.
pub(crate) unsafe fn patch_shape(table: *mut u8, hooks: u32) {
    if hooks & HOOK_TEMPLATE == 0 {
        return;
    }
    // SAFETY: the caller's.
    let shape = unsafe { &mut *(table as *mut <Shape as ObjectType>::VTable) };
    shape.create_defining_geometry = create_geometry_slot;
    shape.update_defining_geometry = update_geometry_slot;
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
    // most-derived class of `object`, `size` bytes long (`TypeInfo::table_size`). A table is `#[repr(C)]` and starts
    // with the table of its base, so the part of a base class is written where the object derives from it.
    unsafe {
        head.write(PatchedHead { magic: MAGIC, original, class, connects: needs_connection(object.get_type(), hooks), is_connected: hooks & CONNECTED != 0, parts: OnceCell::new(), number: Cell::new(0) });
        let table = head.add(1) as *mut u8;
        std::ptr::copy_nonoverlapping(original as *const u8, table, size);
        (*(table as *mut FerroObjectVTable)).on_property_changed_core = if class.is_null() { crate::store::made_slot } else { crate::store::changed_slot };
        if !class.is_null() {
            if object.is::<StyledElement>() {
                let styled = &mut *(table as *mut StyledTable);
                styled.style_key_override = style_key_slot;
                if hooks & HOOK_DATA_CONTEXT != 0 {
                    let mut cold = *styled.cold;
                    cold.on_data_context_begin_update = data_context_begin_slot;
                    cold.on_data_context_end_update = data_context_end_slot;
                    styled.cold = Box::leak(Box::new(cold));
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
        if hooks & HOOK_PEER != 0 {
            crate::managed_automation::patch(table, object);
        }
        if object.is::<Visual>() && hooks & HOOK_INTERFACES != 0 {
            crate::managed_interfaces::patch(table, object);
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
            if hooks & (HOOK_BOUNDS | HOOK_MEASURE_INVALIDATED) != 0 {
                let mut cold = *layout.cold;
                if hooks & HOOK_BOUNDS != 0 {
                    cold.arrange_core = arrange_core_slot;
                }
                if hooks & HOOK_MEASURE_INVALIDATED != 0 {
                    cold.on_measure_invalidated = measure_invalidated_slot;
                }
                layout.cold = Box::leak(Box::new(cold));
            }
        }
        if object.is::<InputElement>() && hooks & HOOK_INPUT != 0 {
            crate::managed_events::patch(&mut *(table as *mut InputTable));
        }
        if object.is::<Control>() && hooks & HOOK_LOAD != 0 {
            crate::managed_events::patch_load(&mut *(table as *mut <Control as ObjectType>::VTable));
        }
        if hooks & HOOK_MEMBERS != 0 {
            crate::managed_events::patch_members(table, object);
        }
        crate::managed_events::patch_asked(table, object, hooks);
        if object.is::<TemplatedControl>() && hooks & HOOK_TEMPLATE != 0 {
            let layout = &mut *(table as *mut LayoutTable);
            let mut cold = *layout.cold;
            cold.apply_template = change_template_slot;
            layout.cold = Box::leak(Box::new(cold));
            (*(table as *mut TemplatedTable)).on_apply_template = apply_template_slot;
        }
        crate::class_parts::patch(table, object, hooks);
        let head: &'static PatchedHead = &*head;
        TABLES.with(|tables| tables.borrow_mut().insert(key, head));
        (head as *const PatchedHead).add(1) as *const ()
    }
}

/// The size of the virtual table of the objects of a class. One made at run time, as by another language, has the table of the class it derives from.
fn table_size(class: &'static TypeInfo) -> Option<usize> {
    std::iter::successors(Some(class), |class| class.base_type()).find_map(|class| class.table_size())
}

/// Gives an object the table of its class with the slots of `hooks`, and of the class of .NET it is made for. `false` where no size of a table is
/// known, which every class of objects has or one above it: the last error names the class.
fn give_table(object: &FerroObject, hooks: u32, class: *const ManagedClass) -> bool {
    let head = head_of(object);
    let original = head.map_or_else(|| std::ptr::from_ref(FerroObject::vtable_of::<FerroObject>(object)), |head| head.original);
    let hooks = if head.is_some_and(|head| head.is_connected) { hooks | CONNECTED } else { hooks };
    // SAFETY: a class lives as long as the process.
    let known = unsafe { class.as_ref() }.or_else(|| class_of(object));
    let Some(size) = known.map_or_else(|| table_size(object.get_type()), |class| class.table_size) else {
        let name = object.get_type().name();
        ferroui_capi::shim::run(|| Err(ferroui_capi::shim::failed_display(&format_args!("the size of the virtual table of {name} is not known"))));
        return false;
    };
    let table = patched(original, size, hooks, class, object);
    // SAFETY: the table is a copy of the one of the most-derived class of the object, which is
    // instantiated, and `class` (when non-null) lives as long as the process.
    unsafe {
        if !class.is_null() {
            object.set_type_info((*class).type_info);
        }
        object.set_vtable(table);
    }
    true
}

// ---- the classes of .NET ------------------------------------------------------------------------

/// A class of .NET that derives from one of FerroUI, or from another of .NET. It is a type of FerroUI: selectors, themes,
/// properties and their defaults know it.
pub struct ManagedClass {
    pub(crate) type_info: &'static TypeInfo,
    /// The class of FerroUI its objects are made as.
    made_as: &'static TypeInfo,
    /// The class whose theme its objects have.
    style_key: Cell<&'static TypeInfo>,
    /// The size of the virtual table of `made_as` ([`table_size`]).
    table_size: Option<usize>,
    /// What makes an object of the class and the table it gets, known from the first one.
    maker: Cell<Option<Maker>>,
    /// The members its objects override, once .NET has told them: they are known to FerroUI from the moment they are made.
    hooks: Cell<Option<u32>>,
    /// Which of the interfaces of `managed_interfaces.rs` it implements, once one of its objects was asked.
    pub(crate) interfaces: Cell<Option<i32>>,
}

#[derive(Clone, Copy)]
struct Maker {
    make: fn() -> Ref<FerroObject>,
    table: *const (),
    /// The memory an object takes, with the counts before it.
    size: usize,
}

/// Whether a type is a class of .NET.
pub(crate) fn is_managed(class: &TypeInfo) -> bool {
    std::ptr::eq(class.module_path().as_ptr(), MANAGED.as_ptr())
}

type StyledTable = <StyledElement as ObjectType>::VTable;

/// The class of .NET of an object.
pub(crate) fn class_of(object: &FerroObject) -> Option<&'static ManagedClass> {
    // SAFETY: a class lives as long as the process.
    unsafe { head_of(object)?.class.as_ref() }
}

fn style_key_slot(this: &StyledElement) -> &'static TypeInfo {
    class_of(this.upcast()).map_or_else(|| (original_table(this).style_key_override)(this), |class| class.style_key.get())
}

ferroui_base::ferro_thread_local! {
    /// The classes of .NET by the address of their type.
    static CLASSES: RefCell<Addresses<&'static ManagedClass>> = RefCell::new(Addresses::default());
}

/// The type of the class of FerroUI with the type ID `id`, null for none; 0 is the class of all objects, and one below 0 of a crate that is
/// a feature of the library. In a library without the tables of types it is null for a class whose entry was not called, with the reason as the
/// last error: FerroUI may know that class because it uses it, but not how one is made. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_type(id: i64) -> *const TypeInfo {
    if id == 0 {
        return FerroObject::TYPE;
    }
    #[cfg(not(feature = "all-types"))]
    if id > 0 && !ferroui_capi::is_entered(id) {
        not_supported("the entry of this class (ferro_type_<class>) was not called: the library has the classes of the program alone");
        return std::ptr::null();
    }
    ferroui_capi::type_of(id).or_else(|| crate::beside::added_type(id)).map_or(std::ptr::null(), |type_info| type_info as *const TypeInfo)
}

/// The class an object of `class` is made as: for one that can not be made and that applications derive from, the simplest that can. Its
/// constructor is known then, also without the tables of types.
fn stand_in(class: &'static TypeInfo) -> &'static TypeInfo {
    if std::ptr::eq(class, ferroui_base::controls::ResourceProvider::TYPE) {
        return TypeInfo::register_constructor::<crate::managed_resources::ManagedProvider>();
    }
    crate::class_parts::stand_in(class).unwrap_or_else(|| crate::graphics::stand_in(class))
}

/// Makes the class `name` of .NET a type of FerroUI that derives from `parent`. UI thread only.
///
/// # Safety
/// `name` has `length` bytes of UTF-8; `parent` is a type this module gave.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_class(name: *const u8, length: i32, parent: *const TypeInfo) -> *const TypeInfo {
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
    let class: &'static ManagedClass = Box::leak(Box::new(ManagedClass { type_info, made_as, style_key: Cell::new(style_key), table_size: table_size(made_as), maker: Cell::new(None), hooks: Cell::new(None), interfaces: Cell::new(None) }));
    CLASSES.with(|classes| classes.borrow_mut().insert(type_info as *const TypeInfo as usize, class));
    type_info
}

/// Has the objects of a class of .NET take the theme of the class `key`. UI thread only.
///
/// # Safety
/// Both are types this module gave.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_class_style_key(class: *const TypeInfo, key: *const TypeInfo) {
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
pub unsafe extern "C" fn ferro_dotnet_class_hooks(class: *const TypeInfo, hooks: u32) {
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
            class.maker.set(Some(Maker { make, table, size: object.memory().len() + 3 * std::mem::size_of::<usize>() }));
        }
        _ => {
            give_table(&object, 0, std::ptr::null());
        }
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

/// How many objects are made at most with one call.
const AT_ONCE: usize = 64;

/// Makes `count` objects of FerroUI for objects of .NET whose class is `class`, and writes where they are to `made`: how many there
/// are, no more than [`AT_ONCE`], fewer for a failure, and one of what may not wait until .NET asks for it; the status of the failure where there is none. The record of one has a weak `GCHandle` nobody uses, where there is
/// one, else .NET writes one there. The object of a class
/// that can not be made is one of the nearest class above it that can. Those with a weak handle, the first ones, are in the list of the elements the
/// collector is asked about, and .NET adds the others ([`ferro_dotnet_elements_made`](crate::managed_collected::ferro_dotnet_elements_made)).
/// UI thread only.
///
/// # Safety
/// `class` is a type this module gave; `made` has room for `count`.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_make(class: *const TypeInfo, count: i32, made: *mut Made) -> i32 {
    let managed = CLASSES.with(|classes| classes.borrow().get(&(class as usize)).copied());
    if managed.and_then(|class| class.maker.get()).is_none() {
        crate::managed_released::if_waiting();
    }
    // SAFETY: the caller's.
    let made_as: &'static TypeInfo = managed.map_or_else(|| unsafe { &*class }, |class| class.made_as);
    // What is no part of a tree, a window or a popup does something when it is made, but for a brush, a pen and a transform.
    let can_wait = made_as.derives_from(Visual::IDENTITY) && !made_as.derives_from(TopLevel::IDENTITY) && !made_as.derives_from(Popup::IDENTITY)
        || ferroui_base::language_binding::is_idle_until_used(made_as);
    let count = count.clamp(0, if can_wait { AT_ONCE as i32 } else { 1 }) as usize;
    let hooks = managed.and_then(|class| class.hooks.get());
    let is_style = made_as.derives_from(ferroui_base::styling::StyleBase::IDENTITY);
    let is_application = made_as.derives_from(Application::IDENTITY);
    let connects = needs_connection(made_as, hooks.unwrap_or(0));
    let mut ready = 0;
    let status = status_of(|| {
        if !can_wait && !ferroui_controls::platform::platform_manager_can_make(made_as) {
            return;
        }
        let mut maker = managed.and_then(|class| class.maker.get());
        if let Some(maker) = &maker {
            crate::managed_released::for_making(maker.size);
        }
        let mut objects = [const { None }; AT_ONCE];
        let mut count_made = 0;
        let before = refusal::count();
        for place in objects.iter_mut().take(count) {
            if count_made == ferroui_capi::RELEASED_AT_ONCE {
                if let Some(maker) = &maker {
                    crate::managed_released::for_making(maker.size);
                }
            }
            let object = match maker {
                Some(maker) => {
                    let object = (maker.make)();
                    // SAFETY: the table is the one of the class for what this constructor makes, as `give_table` gave it to the first;
                    // the object is already instantiated by `(maker.make)()`, and `class.type_info` lives as long as the process.
                    unsafe {
                        if let Some(class) = managed {
                            object.set_type_info(class.type_info);
                        }
                        object.set_vtable(maker.table);
                    }
                    object
                }
                None => {
                    let object = make_first(made_as, managed);
                    maker = managed.and_then(|class| class.maker.get());
                    object
                }
            };
            // One without a part it needs goes, and .NET hears what that is.
            if refusal::since(before) {
                break;
            }
            // SAFETY: the caller's.
            unsafe { made.add(count_made).write(Made { object: &*object, record: std::ptr::null(), handle: 0 }) };
            *place = Some(object);
            count_made += 1;
        }
        // SAFETY: as many are written.
        let made = unsafe { std::slice::from_raw_parts_mut(made, count_made) };
        // What each object needs a table for is done for all of them, with one look at each table.
        if !ferroui_capi::handles_of(objects[..count_made].iter_mut().map(Option::take), |place, handle| made[place].handle = handle) {
            return;
        }
        if let Some(maker) = maker {
            crate::managed_collected::note_made(count_made, maker.size);
        }
        // The first one of a class shows how others are made, or that .NET hears of them in another way.
        let is_of_class = maker.is_some();
        give_records(made, watched_when_made, |object, record| {
            if is_style {
                crate::managed_styles::connect(object);
            }
            if let Some(hooks) = hooks.filter(|_| is_of_class || class_of(object).is_some()) {
                record.set_hooks(hooks);
                record.know();
                if hooks & HOOK_ROOT != 0 {
                    crate::managed_trees::make_root(object);
                }
                if connects {
                    connect(&object.to_ref());
                }
            }
            ready += 1;
        });
        let known = crate::managed_released::give_unused(made);
        crate::managed_collected::add_made(&made[..known]);
        if is_application {
            // SAFETY: the handles keep the objects.
            made.iter().for_each(|one| crate::managed_resources::begin(unsafe { &*one.object }));
        }
    });
    match (ready, status) {
        (0, FERRO_OK) => shim::run(|| Err(shim::fault(FERRO_INVALID_STATE, "FerroUI can not make the object of a class."))),
        (0, status) => status,
        _ => ready,
    }
}

/// Forgets the .NET objects of some elements, for each its handle and the weak `GCHandle` of its object: called when .NET releases the handles, which it
/// holds still. An element that was shown on after its object was gone may have another one by now, which stays.
pub(crate) fn forget(gone: impl Iterator<Item = (FerroHandle, isize)>) {
    // Few are in a table, so mostly there is no block for them.
    let mut held = Vec::new();
    // The lower half of a handle is the number of the record.
    take_from(gone.map(|(handle, data)| (handle as u32, data as *mut c_void)), |address| held.push(address));
    for address in held {
        call(|| forget_held(address));
    }
}

/// Forgets what is in a table by the address of an object ([`hold`]).
#[cold]
fn forget_held(address: usize) {
    OWNERS.with(|owners| owners.borrow_mut().remove(&address));
    crate::managed_scroll::forget(address);
    crate::managed_resources::forget(address);
    crate::managed_search::forget(address);
    crate::managed_selection::forget(address);
    crate::shown::forget_kept(address);
    crate::members_layout::forget(address);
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
pub unsafe extern "C" fn ferro_dotnet_managed_callbacks(callbacks: *const ManagedCallbacks) -> FerroStatus {
    #[cfg(feature = "headless")]
    ferroui_base::language_binding::set_stand_ins(ferroui_platform_integration::headless::stand_in);
    if callbacks.is_null() {
        return FERRO_NULL_POINTER;
    }
    // SAFETY: the caller's.
    let table = unsafe { *callbacks };
    // Once for a program: the functions stay as long as it runs.
    crate::store::tls().callbacks.set(Some(Box::leak(Box::new(table))));
    FERRO_OK
}

/// Makes `data`, a weak `GCHandle`, the .NET object of an element, whose class overrides the members of
/// `hooks`. Called again, it changes them. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_managed_attach(handle: FerroHandle, data: *mut c_void, hooks: u32) -> FerroStatus {
    let Some(object) = object_of(handle) else {
        return FERRO_BAD_HANDLE;
    };
    if attach(&object, data, hooks) { FERRO_OK } else { ferroui_capi::ferro_last_error_code() }
}

/// See [`ferro_dotnet_managed_attach`]; the object has a handle. `false` for one without a table ([`give_table`]).
pub(crate) fn attach(object: &FerroObject, data: *mut c_void, hooks: u32) -> bool {
    let known = know(object, data, hooks);
    if known.is_some_and(|(_, connects)| connects) {
        connect(&object.to_ref());
    }
    known.is_some()
}

/// All of [`attach`] but what tells the object of .NET something at once: its record, and whether [`connect`] is left to do.
fn know(object: &FerroObject, data: *mut c_void, hooks: u32) -> Option<(&'static Record, bool)> {
    let calls = calls_of(object, hooks)?;
    let record = give_record(object);
    calls.note(object, record, data);
    Some((record, calls.connects))
}

/// What the table of an object calls .NET for from now on.
struct Calls {
    hooks: u32,
    /// What it called it for before.
    had: u32,
    /// Whether [`connect`] is left to do.
    connects: bool,
}

/// Has the table of an object call .NET for `hooks` too: `None` where that can not be.
fn calls_of(object: &FerroObject, hooks: u32) -> Option<Calls> {
    let (before, head) = (peer_of(object), head_of(object));
    // SAFETY: a class lives as long as the process.
    let class = head.and_then(|head| unsafe { head.class.as_ref() });
    let had = before.map_or(0, |peer| peer.hooks);
    let hooks = hooks | had;
    // One FerroUI made gets a table that tells .NET its changes, which one of a class of .NET has since it was made.
    let is_new = before.is_none() && class.is_none();
    if (is_new || hooks != had) && !give_table(object, hooks, class.map_or(std::ptr::null(), |class| class)) {
        return None;
    }
    Some(Calls { hooks, had, connects: before.is_none_or(|peer| !peer.is_known) && head_of(object).is_none_or(|head| head.connects) })
}

impl Calls {
    /// The record of the object says so. `data` is the weak `GCHandle` of its object of .NET.
    fn note(&self, object: &FerroObject, record: &Record, data: *mut c_void) {
        record.data.set(data);
        record.set_hooks(self.hooks);
        record.know();
        hold_from_before(object);
        crate::managed_scroll::listen(self.hooks);
        if self.hooks & HOOK_ROOT != 0 && self.had & HOOK_ROOT == 0 {
            crate::managed_trees::make_root(object);
        }
    }
}

/// As [`know`], for objects .NET makes its own for next: each gets a handle with one more reference, and its record says that an object is due. One thing is
/// done after the other for all of them, so that they wait for their memory together. How many there are, up to the first one that can not call .NET for `hooks`.
///
/// # Safety
/// `made` has the addresses of objects, [`AT_ONCE`] at most, that are not known yet.
pub(crate) unsafe fn know_due(made: &mut [Made], hooks: u32) -> usize {
    // First of all, as only the UI thread has handles: nothing is changed on another one.
    let first = made.as_mut_ptr();
    // SAFETY: the caller's. One after the other is read and then written.
    let objects = (0..made.len()).map(|place| Some(unsafe { &*(*first.add(place)).object }.to_ref()));
    if !ferroui_capi::handles_of(objects, |place, handle| unsafe { (*first.add(place)).handle = handle }) {
        return 0;
    }
    // Most calls are for one: nothing is prepared for those that do not come.
    let (mut calls, mut count) = ([const { MaybeUninit::uninit() }; AT_ONCE], 0);
    for (one, calls) in made.iter().zip(&mut calls) {
        // SAFETY: the handle keeps the object.
        let Some(known) = (one.handle != 0).then(|| calls_of(unsafe { &*one.object }, hooks)).flatten() else { break };
        calls.write(known);
        count += 1;
    }
    let (made, refused) = made.split_at_mut(count);
    refused.iter().filter(|one| one.handle != 0).for_each(|one| _ = ferroui_capi::ferro_release(one.handle));
    let mut calls = calls[..count].iter();
    // FerroUI may hear of any property at once: .NET gives only those it made itself a value without a call, so nobody looks for what one of these hears.
    give_records(made, |_| Marks::ALL, |object, record| {
        if let Some(calls) = calls.next() {
            // SAFETY: the first `count` of them are written.
            let calls: &Calls = unsafe { calls.assume_init_ref() };
            calls.note(object, record, std::ptr::null_mut());
            // What it has already is told to the object of .NET, which is not there yet.
            record.set_due(calls.connects);
        }
    });
    count
}

/// An object got a template of .NET: it asks when that is applied.
pub(crate) fn hear_template(object: &FerroObject) {
    if let Some((record, handle)) = record_of(object).filter(|record| record.hooks.get() & HOOK_TEMPLATE == 0).zip(ferroui_capi::known_handle(object)) {
        ferro_dotnet_managed_attach(handle, record.data.get(), HOOK_TEMPLATE);
    }
}

/// Whether [`connect`] does anything for the objects of a class with these hooks: a table says it for all that have it (`PatchedHead::connects`).
fn needs_connection(class: &TypeInfo, hooks: u32) -> bool {
    hooks & HOOK_SIGNALS != 0 || class.derives_from(TopLevel::IDENTITY) || class.derives_from(AutomationPeer::IDENTITY) || crate::class_parts::connects(class)
}

/// What an element FerroUI tells .NET of needs beyond its table. Some of it is told at once, so .NET has its object. An element may have one object of
/// .NET after another: the handlers that stay with the element are added for the first, and its table says so from then on.
pub(crate) fn connect(object: &Ref<FerroObject>) {
    let is_first = head_of(object).is_none_or(|head| !head.is_connected);
    if is_first {
        let hooks = peer_of(object).map_or(0, |peer| peer.hooks);
        give_table(object, hooks | CONNECTED, class_of(object).map_or(std::ptr::null(), |class| class));
    }
    let found;
    let parts = match head_of(object) {
        Some(head) => head.parts.get_or_init(|| crate::class_parts::of(object.get_type())),
        None => {
            found = crate::class_parts::of(object.get_type());
            &found
        }
    };
    if is_first {
        if let Some(top_level) = object.cast::<TopLevel>() {
            connect_top_level(&top_level);
        }
        if let Some(window) = object.cast::<Window>() {
            connect_window(&window);
        }
        crate::class_parts::connect(parts, object);
    }
    if let Some(peer) = object.cast::<AutomationPeer>() {
        let told = crate::managed_automation::tell_changes(&peer);
        hold(object);
        SUBSCRIPTIONS.with(|all| all.borrow_mut().entry(address_of(object)).or_default().peer = Some(told));
    }
    crate::class_parts::tell(parts, object);
    if peer_of(object).is_some_and(|peer| peer.hooks & HOOK_SIGNALS != 0) {
        crate::managed_events::OVERRIDDEN_SIGNALS.iter().for_each(|member| hear_signal(object, *member));
    }
}

/// Has FerroUI tell .NET an event of an object from now on (`signal` in `members`), once however often it is asked, as long as .NET has the object.
/// Nothing for an object without the event.
fn hear_signal(object: &Ref<FerroObject>, member: i32) {
    let address = address_of(object);
    let is_heard = SUBSCRIPTIONS.with(|all| all.borrow().get(&address).is_some_and(|known| known.signals.iter().any(|one| one.0 == member)));
    // Outside the borrow: a subscription calls the object.
    let told = if is_heard { None } else { crate::managed_events::connect_signal(object, member) };
    if let Some(told) = told {
        hold(object);
        SUBSCRIPTIONS.with(|all| all.borrow_mut().entry(address).or_default().signals.push((member, told)));
    }
}

/// Somebody in .NET hears an event of an object from now on, by its number in `members`. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_hear_signal(object: FerroHandle, member: i32) -> FerroStatus {
    let Some(object) = object_of(object) else {
        return FERRO_BAD_HANDLE;
    };
    status_of(|| hear_signal(&object, member))
}

/// Tells .NET that a top level closed, whoever did it.
fn connect_top_level(window: &Ref<TopLevel>) {
    let weak = window.downgrade();
    window
        .closed(move || {
            let Some(window) = weak.upgrade() else { return };
            if let Some((peer, calls)) = managed(root(&window)) {
                // SAFETY: .NET gave the function and the data for this object.
                unsafe { (calls.closed)(peer.data) };
            }
        })
        .detach();
}

/// Tells .NET what becomes of a window, whoever does it: it keeps the object of an open one.
fn connect_window(window: &Ref<Window>) {
    let weak = window.downgrade();
    window
        .closing(move |args| {
            let Some(window) = weak.upgrade() else { return };
            // Nobody in .NET keeps the others from closing.
            if let Some((peer, calls)) = managed(root(&window)).filter(|(peer, _)| peer.hooks & HOOK_CLOSING != 0) {
                // SAFETY: .NET gave the function and the data for this object.
                if unsafe { (calls.closing)(peer.data, args.close_reason() as i32, args.is_programmatic()) } {
                    args.set_cancel(true);
                }
            }
        })
        .detach();
    let weak = window.downgrade();
    window
        .opened(move || {
            if let Some(window) = weak.upgrade() {
                crate::managed_trees::tell(root(&window), crate::managed_trees::OPENED, [std::ptr::null(); 3]);
            }
        })
        .detach();
}

/// Sets the scaling of a headless window: the layout rounds to its pixels. UI thread only.
#[cfg(feature = "headless")]
#[no_mangle]
pub extern "C" fn ferro_dotnet_window_set_scaling(window: FerroHandle, scaling: f64) -> FerroStatus {
    use ferroui_platform_integration::headless::HeadlessWindowExtensions;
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
pub extern "C" fn ferro_dotnet_window_set_scaling(_window: FerroHandle, _scaling: f64) -> FerroStatus {
    not_supported(NO_HEADLESS)
}

/// The `GCHandle` of the .NET object of an element, null where it has none. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_managed_data(handle: FerroHandle) -> *mut c_void {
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

/// What a call for a window without a screen is told by a library that has none.
#[cfg(not(feature = "headless"))]
pub(crate) const NO_HEADLESS: &str = "this library has no platform without a screen";

/// The status of a call that asks for what there is not: the last error says what that is.
#[cold]
pub(crate) fn not_supported(what: &'static str) -> FerroStatus {
    ferroui_capi::shim::run(|| Err(ferroui_capi::shim::fault(ferroui_capi::FERRO_NOT_SUPPORTED, what)))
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
pub unsafe extern "C" fn ferro_dotnet_base_measure(h: FerroHandle, width: f64, height: f64, out: *mut f64) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { base_layout(h, Size::new(width, height), out, |table, element, size| (table.measure_override)(element, size)) }
}

/// `base.ArrangeOverride(size)`: as [`ferro_dotnet_base_measure`]. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_base_arrange(h: FerroHandle, width: f64, height: f64, out: *mut f64) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { base_layout(h, Size::new(width, height), out, |table, element, size| (table.arrange_override)(element, size)) }
}

/// Builds the visual tree of a templated control (`Layoutable::apply_template`). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_apply_template(handle: FerroHandle) -> FerroStatus {
    with_layoutable(handle, Layoutable::apply_template)
}

/// Where .NET reads what the layout knows of an element.
#[no_mangle]
pub extern "C" fn ferro_dotnet_layout_places() -> ferroui_base::layout::LayoutPlaces {
    Layoutable::PLACES
}

/// Turns the events of the layout of an element on or off: 1, `effective_viewport_changed`; 2,
/// `layout_updated`. The element has a .NET object. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_layout_events(handle: FerroHandle, event: i32, on: bool) -> FerroStatus {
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

/// A template of .NET: of a control, of data (`managed_content.rs`), or of a part of a control. Also another object an application writes and FerroUI asks: an
/// easing, a transition between pages, a collection of fonts.
pub(crate) struct ManagedTemplate {
    pub(crate) data: *mut c_void,
    /// A data template that takes the control it built before, as it said when it was last asked.
    pub(crate) recycles: Cell<bool>,
    /// Whether it is a template of a tree, when that was asked.
    pub(crate) has_branches: Cell<Option<bool>>,
    pub(crate) this: Weak<ManagedTemplate>,
}

impl Drop for ManagedTemplate {
    fn drop(&mut self) {
        // No control has it any more, and .NET has let go of it, but what is finalized with the object of .NET may have that still.
        crate::managed_collected::let_go(self.data);
        let _ = TEMPLATES.try_with(|templates| templates.set(templates.get() - 1));
    }
}

/// The template of a handle of [`ferro_dotnet_template`].
pub(crate) fn template_numbered(handle: i64) -> Option<Rc<ManagedTemplate>> {
    if handle == 0 {
        return None;
    }
    ferroui_capi_base::opaque::get_rc(handle as FerroHandle).ok()
}

/// A template of FerroUI that .NET has read: that of a theme.
struct ReadTemplate(Rc<dyn IControlTemplate>);

/// The template of a control for a handle: one of .NET, or one of FerroUI that .NET has read.
pub(crate) fn control_template(handle: i64) -> Option<Rc<dyn IControlTemplate>> {
    let of_net = template_numbered(handle).map(|template| template as Rc<dyn IControlTemplate>);
    of_net.or_else(|| Some(ferroui_capi_base::opaque::get_rc::<ReadTemplate>(handle as FerroHandle).ok()?.0.clone()))
}

/// Writes the template of a control as .NET reads it: its own object, or for one of FerroUI a handle .NET owns, with the address of the template.
pub(crate) fn write_template(template: &Rc<dyn IControlTemplate>, form: &mut ValueForm) {
    match template.as_any().and_then(|template| template.downcast_ref::<ManagedTemplate>()) {
        Some(known) => (form.what, form.value) = (7, known.data as u64),
        None => {
            let handle = ferroui_capi_base::opaque::insert_rc(Rc::new(ReadTemplate(template.clone())));
            (form.what, form.kind, form.value, form.second) = (12, 6, handle, Rc::as_ptr(template).cast::<c_void>() as u64);
        }
    }
}

/// Builds a template of FerroUI that .NET has read for a control: the handle of its root, 0 for none, and in `names` that of its names
/// ([`ferro_dotnet_name_find`]), which .NET owns. UI thread only.
///
/// # Safety
/// `names` is writable.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_template_build(template: FerroHandle, control: FerroHandle, names: *mut FerroHandle) -> FerroHandle {
    let mut root = 0;
    status_of(|| {
        let control = object_of(control).and_then(|control| control.cast::<TemplatedControl>());
        let Some((template, control)) = control_template(template as i64).zip(control) else { return };
        let Some((built, scope)) = template.build(&control).map(TemplateResult::deconstruct) else { return };
        root = handle_of(built.upcast()).unwrap_or_default();
        // SAFETY: the caller's.
        unsafe { *names = ferroui_capi_base::opaque::insert_rc(Rc::new(scope)) };
    });
    root
}

/// The handle of the element with a name in what [`ferro_dotnet_template_build`] built, 0 for none. UI thread only.
///
/// # Safety
/// `name` has `length` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_name_find(names: FerroHandle, name: *const u8, length: i64) -> FerroHandle {
    // SAFETY: the caller's.
    let name = unsafe { slice(name, length) };
    let mut found = 0;
    status_of(|| {
        let names = ferroui_capi_base::opaque::get_rc::<NameScopeRef>(names).ok();
        let named = names.zip(std::str::from_utf8(name).ok()).and_then(|(names, name)| names.0.find(name));
        found = named.and_then(handle_of).unwrap_or_default();
    });
    found
}

/// [`managed`] for a template: the object of .NET keeps what that builds, and an element FerroUI made, which has the template of a style, gets one now.
fn managed_to_build(object: &FerroObject) -> Option<(Peer, &'static ManagedCallbacks)> {
    if peer_of(object).is_none() {
        crate::managed_styles::make_known(object);
    }
    managed(object)
}

impl ManagedTemplate {
    /// What .NET builds of the template for an object, with the names in it.
    fn built(&self, owner: &FerroObject) -> Option<(FerroHandle, NameScopeRef)> {
        let (peer, calls) = managed_to_build(owner)?;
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
        Some((root, scope))
    }
}

impl ITemplateWithParam<Ref<TemplatedControl>, Option<TemplateResult<Ref<Control>>>> for ManagedTemplate {
    fn build(&self, control: &Ref<TemplatedControl>) -> Option<TemplateResult<Ref<Control>>> {
        let (root, scope) = self.built(self::root(control))?;
        let child = control_of(root)?;
        set_template_child(self::root(control), address_of(self::root(&child)));
        Some(TemplateResult::new(child, scope))
    }
}

impl IControlTemplate for ManagedTemplate {
    fn as_any(&self) -> Option<&dyn Any> {
        Some(self)
    }
}

/// A template of .NET for one part of a control, as a focus adorner or the panel of its items: the object of .NET has what it builds.
pub(crate) struct PartTemplate {
    template: Rc<ManagedTemplate>,
    owner: WeakRef<FerroObject>,
}

impl ITemplate for PartTemplate {
    fn build(&self) -> BoxedValue {
        Rc::new(ITemplateOf::<Option<Ref<Control>>>::build_typed(self))
    }
}

impl ITemplateOf<Option<Ref<Control>>> for PartTemplate {
    fn build_typed(&self) -> Option<Ref<Control>> {
        let owner = self.owner.upgrade()?;
        let (peer, calls) = managed_to_build(&owner)?;
        // SAFETY: .NET gave the function, the template and the object. There is no scope for the names.
        let part = control_of(unsafe { (calls.build_template)(peer.data, self.template.data, 0) })?;
        // FerroUI gives it its data context.
        crate::store::give_back_on((*part).upcast(), StyledElement::data_context_property().as_property());
        Some(part)
    }
}

/// A template of the decorations a window draws; without a result there are none.
impl IWindowDrawnDecorationsTemplate for PartTemplate {
    fn build_typed(&self) -> TemplateResult<Ref<WindowDrawnDecorationsContent>> {
        let built = self.owner.upgrade().and_then(|owner| self.template.built(&owner));
        let content = built.and_then(|(root, scope)| Some(TemplateResult::new(object_of(root)?.cast::<WindowDrawnDecorationsContent>()?, scope)));
        content.unwrap_or_else(|| TemplateResult::new(WindowDrawnDecorationsContent::new(), NameScopeRef::new(NameScope::new())))
    }
}

/// What a template of .NET, by its handle, is in a setter for a property of FerroUI: one value for all elements, or for a part of a control a template of its own
/// for each. `None`: the property takes no template, or needs one.
pub(crate) fn template_in_setter(own: &'static FerroProperty, handle: i64) -> Option<SetterValue> {
    let of = own.property_type();
    if of == TypeId::of::<Option<Rc<dyn IControlTemplate>>>() {
        return Some(SetterValue::Value(Rc::new(Some(control_template(handle)?))));
    }
    let template = template_numbered(handle)?;
    if of == TypeId::of::<Option<Rc<dyn IDataTemplate>>>() {
        Some(SetterValue::Value(Rc::new(Some(template as Rc<dyn IDataTemplate>))))
    } else {
        Some(SetterValue::Template(Rc::new(PartSetter { template, of })))
    }
}

/// See [`template_in_setter`]; `of` is the type of the property.
struct PartSetter {
    template: Rc<ManagedTemplate>,
    of: TypeId,
}

impl ITemplate for PartSetter {
    fn build(&self) -> BoxedValue {
        // The element is gone.
        Rc::new(ManagedObject::default())
    }

    fn build_for(&self, target: &StyledElement) -> BoxedValue {
        let part = part_template(target.upcast(), self.template.clone());
        if self.of == TypeId::of::<Option<Rc<dyn IWindowDrawnDecorationsTemplate>>>() {
            Rc::new(Some(part as Rc<dyn IWindowDrawnDecorationsTemplate>))
        } else if self.of == TypeId::of::<Rc<dyn ITemplateOf<Option<Ref<Panel>>>>>() {
            Rc::new(part as Rc<dyn ITemplateOf<Option<Ref<Panel>>>>)
        } else {
            Rc::new(Some(part as Rc<dyn ITemplateOf<Option<Ref<Control>>>>))
        }
    }
}

/// A template of .NET for a part of a control.
pub(crate) fn part_template(owner: &FerroObject, template: Rc<ManagedTemplate>) -> Rc<PartTemplate> {
    Rc::new(PartTemplate { template, owner: owner.to_ref().downgrade() })
}

impl ITemplateOf<Option<Ref<Panel>>> for PartTemplate {
    fn build_typed(&self) -> Option<Ref<Panel>> {
        ITemplateOf::<Option<Ref<Control>>>::build_typed(self)?.cast::<Panel>()
    }
}

/// A handle of a template of .NET or of another object FerroUI asks (an easing, a transition between pages, a collection of fonts), whose weak `GCHandle` is `data`:
/// for a property that has one, until .NET releases it. The controls that have it then keep it, and the weak handle is used again when none does. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_template(data: *mut c_void) -> FerroHandle {
    TEMPLATES.with(|templates| templates.set(templates.get() + 1));
    ferroui_capi_base::opaque::insert_rc(Rc::new_cyclic(|this| ManagedTemplate { data, recycles: Cell::new(false), has_branches: Cell::new(None), this: this.clone() }))
}

/// Registers the names of a template of .NET in the name scope it is built in (`scope`, as `build_template` was given it), with a zero between
/// them. UI thread only.
///
/// # Safety
/// `names` has `names_length` bytes, and `elements` has `count` handles.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_scope_fill(scope: i64, names: *const c_char, names_length: i64, elements: *const FerroHandle, count: i32) -> FerroStatus {
    let scope = SCOPES.with(|scopes| usize::try_from(scope - 1).ok().and_then(|at| scopes.borrow().get(at).cloned()));
    let Some(scope) = scope else {
        return FERRO_INVALID_ARGUMENT;
    };
    // SAFETY: the caller's.
    let (names, elements) = unsafe { (slice(names.cast::<u8>(), names_length), slice(elements, count.into())) };
    let is_registered = |(name, element): (&[u8], &FerroHandle)| {
        let (Ok(name), Some(element)) = (std::str::from_utf8(name), object_of(*element)) else { return false };
        scope.0.try_register(name, element).is_ok()
    };
    // Each of them is registered, also after one that could not be.
    let refused = names.split(|byte| *byte == 0).zip(elements).filter(|part| !is_registered(*part)).count();
    if refused == 0 { FERRO_OK } else { FERRO_INVALID_ARGUMENT }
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
    /// What tells it from all others.
    pub(crate) fn number(&self) -> i64 {
        self.id
    }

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

    /// The element the item is. .NET is asked once for one after another, and not where its list says that none is an element.
    fn element(&self) -> Option<Ref<FerroObject>> {
        if NO_ELEMENT.with(Cell::get) == self.id || !ITEMS.with(|items| items.borrow().get(&self.owner).is_some_and(|items| items.list != LIST_OF_OBJECTS)) {
            return None;
        }
        let (peer, calls, index) = self.place().filter(|place| place.2 >= 0)?;
        // SAFETY: .NET gave the function and the data.
        let element = control_of(unsafe { (calls.item_control)(peer.data, index) }).map(Ref::upcast);
        if element.is_none() {
            NO_ELEMENT.with(|last| last.set(self.id));
        }
        element
    }

    /// The index of the item now. Items are asked for one after another, so it is looked for beside the last one first: also where they came one by one, as those put in front of
    /// each other, whose numbers go down.
    pub(crate) fn index(&self) -> Option<i32> {
        let items = items_of(self.owner)?;
        let items = items.snapshot();
        let last = LAST_PLACE.with(Cell::get);
        let near = items.get(last).and_then(|known| usize::try_from(last as i64 + self.id - known.id).ok());
        let is_here = |at: &usize| items.get(*at).is_some_and(|item| item.id == self.id);
        let index = near.into_iter().chain([last + 1, last.wrapping_sub(1)]).find(is_here).or_else(|| {
            #[cfg(test)]
            tests::SEARCHES.with(|searches| searches.set(searches.get() + 1));
            items.iter().position(|item| item.id == self.id)
        })?;
        LAST_PLACE.with(|place| place.set(index));
        i32::try_from(index).ok()
    }

    /// The index of the item, or `-1 - n` for the `n`-th of those that leave the items with the change that is being told.
    pub(crate) fn place_now(&self) -> Option<i32> {
        match self.leaves() {
            Some((place, false)) => Some(-1 - place),
            _ => self.index(),
        }
    }

    /// The place of the item among those that leave with the change that is being told, and whether it is among the items again after it, at another place.
    pub(crate) fn leaves(&self) -> Option<(i32, bool)> {
        LEAVING.with(|all| {
            let all = all.borrow();
            let (leaving, are_moved) = all.get(&self.owner)?;
            // Those that came together have their numbers in order, and they are asked for one after another.
            let is_here = |at: &usize| leaving.get(*at).is_some_and(|item| item.id == self.id);
            let near = usize::try_from(self.id - leaving.first()?.id).ok();
            let last = LAST_LEFT.with(Cell::get);
            let place = near.into_iter().chain([last, last + 1]).find(is_here).or_else(|| leaving.iter().position(|item| item.id == self.id))?;
            LAST_LEFT.with(|left| left.set(place));
            Some((i32::try_from(place).ok()?, *are_moved))
        })
    }
}

/// The item a control is itself, among the items of the control above it: also one that is not shown yet. An item that is a control is a
/// logical child of the control with the items, at the same place where all of them are controls, which is looked at first.
pub(crate) fn item_that_is(control: &Ref<Control>) -> Option<BoxedValue> {
    let owner = control.parent()?;
    let items = items_of(address_of((*owner).upcast()))?.snapshot();
    let (peer, calls) = managed((*owner).upcast())?;
    let place = owner.logical_children().index_of(&control.clone().upcast());
    // SAFETY: .NET gave the function and the data.
    let is_here = |at: &usize| control_of(unsafe { (calls.item_control)(peer.data, *at as i32) }).is_some_and(|item| item.ptr_eq(control));
    let at = place.into_iter().chain(0..items.len()).find(|at| *at < items.len() && is_here(at))?;
    Some(Rc::new(items[at].clone()))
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

ferroui_base::ferro_thread_local! {
    /// The numbers of the records of those with items, as long as .NET holds them.
    static OWNERS: RefCell<Addresses<u32>> = RefCell::new(Addresses::default());
    /// The items by their owner.
    static ITEMS: RefCell<Addresses<Items>> = RefCell::new(Addresses::default());
    /// The item that was asked for last and is no element: what an item is does not change.
    static NO_ELEMENT: Cell<i64> = const { Cell::new(-1) };
    /// The items that leave with the change .NET tells now, by their owner, and whether that moves them.
    static LEAVING: RefCell<Addresses<(Vec<ManagedItem>, bool)>> = RefCell::new(Addresses::default());
    static NEXT_ITEM: Cell<i64> = const { Cell::new(0) };
    /// The places of the items .NET wants to be selected when a control gets its items.
    static WANTED: RefCell<Vec<i32>> = const { RefCell::new(Vec::new()) };
    /// Where the item was that was looked for last.
    static LAST_PLACE: Cell<usize> = const { Cell::new(0) };
    /// The same among the items that leave.
    static LAST_LEFT: Cell<usize> = const { Cell::new(0) };
}

/// The key of the items of a control: its address.
pub(crate) fn owner_of(object: &FerroObject) -> usize {
    let address = address_of(object);
    hold(object);
    OWNERS.with(|owners| owners.borrow_mut().insert(address, object.record_number()));
    address
}

/// The items of a control as FerroUI knows them.
struct Items {
    tokens: Rc<FerroList<ManagedItem>>,
    /// Which list they are of (`LIST_…`).
    list: i32,
    /// How many there are was told before the list said what has changed.
    is_ahead: bool,
}

/// The items of a control, by its address.
pub(crate) fn items_of(owner: usize) -> Option<Rc<FerroList<ManagedItem>>> {
    ITEMS.with(|items| items.borrow().get(&owner).map(|items| items.tokens.clone()))
}

/// Whether a source has the items FerroUI knows of a control.
pub(crate) fn has_items(owner: &FerroObject, source: &ItemsSource) -> bool {
    items_of(address_of(owner)).is_some_and(|items| ItemsSource::from(items) == *source)
}

fn while_leaving(owner: usize, leaving: (Vec<ManagedItem>, bool), change: impl FnOnce()) {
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

/// How the items of .NET changed, as the arguments of the event of a collection have it: a list that is not there has a count of -1.
#[derive(Clone, Copy)]
pub(crate) struct ItemsChange {
    /// `NotifyCollectionChangedAction` of .NET, or one of `LIST_…`.
    pub(crate) action: i32,
    pub(crate) new_index: i32,
    pub(crate) new_count: i32,
    pub(crate) old_index: i32,
    pub(crate) old_count: i32,
    /// How many items there are now.
    pub(crate) count: i32,
}

// The items are those of another list (`FerroItemList` in .NET); with a count of -1 there are none to select from yet.
/// One that may have elements among its items.
const LIST_ANOTHER: i32 = 5;
/// One whose items are of a type that no element has.
const LIST_OF_OBJECTS: i32 = 6;
/// The one of the control itself, which an application puts items into.
const LIST_OF_CONTROL: i32 = 7;
/// None of these, but the one there is: it has another count of items, and says what has changed after this.
const LIST_AHEAD: i32 = 8;

/// Tells an items control, a box that completes what is typed, a page with several, or a selection of its own how the items of .NET changed (`ItemsChange`), of which there
/// are `count` now. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_items_changed(
    object: FerroHandle, action: i32, new_index: i32, new_count: i32, old_index: i32, old_count: i32, count: i32,
) -> FerroStatus {
    let change = ItemsChange { action, new_index, new_count, old_index, old_count, count };
    let Some(object) = object_of(object) else {
        return FERRO_BAD_HANDLE;
    };
    if let Some(selection) = object.downcast_ref::<ManagedSelection>() {
        return selection.items_changed(change);
    }
    let of_control: crate::class_parts::ItemsOf = ItemsControl::items_source_property;
    let Some(place) = object.is::<ItemsControl>().then_some(of_control).or_else(|| crate::class_parts::items(&object)) else {
        return FERRO_TYPE_MISMATCH;
    };
    // The items of a list FerroUI gave the control itself, as one of a page its tab control, are there.
    let source = place().as_property();
    if !crate::shown::is_kept(&object, source) && crate::store::net_beside(source).is_some_and(|net| matches!(crate::shown::giver(&object, net, source), Some((_, true)))) {
        return FERRO_OK;
    }
    let key = owner_of(&object);
    let is_ahead = action == LIST_AHEAD;
    let is_change = action < LIST_ANOTHER || is_ahead;
    if let Some(items) = items_of(key).filter(|_| is_change) {
        let was_ahead = ITEMS.with(|all| all.borrow_mut().get_mut(&key).is_some_and(|items| std::mem::replace(&mut items.is_ahead, is_ahead)));
        // The list says what was told ahead of it.
        let is_known = was_ahead && usize::try_from(count) == Ok(items.count());
        if is_known {
            return FERRO_OK;
        }
        let (status, goes) = change_list(key, &items, change);
        return if goes && status == FERRO_OK { status_of(|| unselect_gone(&object, key)) } else { status };
    }
    // The first items of a control are in a list of its own.
    let list = if is_change { LIST_OF_CONTROL } else { action };
    status_of(|| {
        // Without a count there are no items to select from yet.
        let items = usize::try_from(count).ok().map(|count| Rc::new(FerroList::from_items(new_items(key, count))));
        let before = ITEMS.with(|all| match &items {
            Some(items) => all.borrow_mut().insert(key, Items { tokens: items.clone(), list, is_ahead }),
            None => all.borrow_mut().remove(&key),
        });
        let source = items.map(ItemsSource::from);
        if let Some(control) = object.downcast_ref::<SelectingItemsControl>() {
            crate::managed_selection::select_wanted(control);
        }
        // The property of .NET has the list an application gave, which is none where it puts the items into the control.
        crate::shown::kept_there(&object, place(), source.map(Some));
        if before.is_some_and(|before| before.tokens.count() > 0) {
            unselect_gone(&object, key);
        }
    })
}

/// The selection of a tree loses the items a row has not any more, where all of them are others now: FerroUI finds those of a row by the data context of
/// the rows below it, which is the object of .NET. It looks at all that is selected, so it is asked only where items have gone.
fn unselect_gone(object: &FerroObject, key: usize) {
    let Some(tree) = object.downcast_ref::<TreeViewItem>().and_then(|row| row.find_logical_ancestor_of_type::<TreeView>(false)) else { return };
    let selected = tree.selected_items();
    let is_gone = |item: &Option<BoxedValue>| item.as_ref().and_then(|item| item.downcast_ref::<ManagedItem>()).is_some_and(|item| item.owner == key && item.index().is_none());
    for item in selected.snapshot().iter().filter(|item| is_gone(item)) {
        selected.remove(item);
    }
}

/// The places of the items that are elements marked as selected, where an application put the items into the control itself: each of them is a logical
/// child of it. .NET is asked for the place of a marked one only.
pub(crate) fn marked_items(control: &SelectingItemsControl) -> Vec<i32> {
    let key = address_of(control.upcast());
    if ITEMS.with(|items| items.borrow().get(&key).is_none_or(|items| items.list != LIST_OF_CONTROL || items.tokens.count() == 0)) {
        return Vec::new();
    }
    let is_selected = SelectingItemsControl::is_selected_property();
    let place = |child: &Ref<Control>| item_that_is(child)?.downcast_ref::<ManagedItem>()?.index();
    let children = control.logical_children().snapshot();
    let marked = children.iter().filter_map(|child| child.clone().cast::<Control>());
    let marked = marked.filter(|child| child.is_set(is_selected.as_property()) && SelectingItemsControl::get_is_selected(child));
    let mut places: Vec<i32> = marked.filter_map(|child| place(&child)).collect();
    places.sort_unstable();
    places
}

/// Which items a control is to select as soon as its selection has the items it gets next: their places, -1 for one that is none of them. UI
/// thread only.
///
/// # Safety
/// `places` has `count` numbers.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_selection_wants(places: *const i32, count: i32) {
    let places = match usize::try_from(count) {
        // SAFETY: the caller's.
        Ok(count) if count > 0 && !places.is_null() => unsafe { std::slice::from_raw_parts(places, count) }.to_vec(),
        _ => Vec::new(),
    };
    WANTED.with(|wanted| wanted.replace(places));
}

/// Those places, once.
pub(crate) fn wanted_places() -> Vec<i32> {
    WANTED.with(RefCell::take)
}

/// Those items, once.
pub(crate) fn wanted_items(owner: usize) -> Option<Vec<ManagedItem>> {
    let places = wanted_places();
    let items = items_of(owner).filter(|_| !places.is_empty())?;
    let items = items.snapshot();
    Some(places.iter().map(|place| usize::try_from(*place).ok().and_then(|place| items.get(place).cloned()).unwrap_or(ManagedItem { id: -1, owner })).collect())
}

/// Changes the items of a control. What does not say where the items are, or how many, makes all of them new, as a change does after which there would be
/// more items than there are, or fewer: a handler that heard of it before changed the list again.
/// It answers whether items have gone with it, too.
fn change_list(owner: usize, items: &FerroList<ManagedItem>, change: ItemsChange) -> (FerroStatus, bool) {
    let range = |index: i32, count: i32| usize::try_from(index).ok().zip(usize::try_from(count).ok());
    let (held, now) = (items.count(), usize::try_from(change.count).unwrap_or(0));
    let leave = |at: usize, count: usize, does: &dyn Fn()| while_leaving(owner, (items.snapshot()[at..at + count].to_vec(), change.action == 3), does);
    let goes = Cell::new(held > 0);
    let status = status_of(|| match (change.action, range(change.new_index, change.new_count), range(change.old_index, change.old_count)) {
        (0, Some((at, count)), _) if held + count <= now => {
            goes.set(false);
            items.insert_range(at.min(held), new_items(owner, count));
        }
        (1, _, Some((at, count))) if at + count <= held && held - count >= now => leave(at, count, &|| items.remove_range(at, count)),
        (2, Some((at, count)), Some((_, before))) if count == before && at + count <= held => leave(at, count, &|| {
            for (offset, item) in new_items(owner, count).into_iter().enumerate() {
                items.set(at + offset, item);
            }
        }),
        (3, Some((target, _)), Some((at, count))) if at + count <= held => {
            goes.set(false);
            leave(at, count, &|| items.move_range(at, count, target));
        }
        _ => drop(items.replace_all(new_items(owner, now))),
    });
    (status, goes.get())
}

/// The container of an item of an items control, or the index of a container (`container` not 0, the
/// index in `out_index`). A handle .NET releases. UI thread only.
///
/// # Safety
/// `out_index` is null or has one value.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_items_container(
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
pub extern "C" fn ferro_dotnet_items_scroll_into_view(handle: FerroHandle, index: i32) -> FerroStatus {
    let Some(control) = object_of(handle).and_then(|object| object.cast::<ItemsControl>()) else {
        return FERRO_TYPE_MISMATCH;
    };
    status_of(|| control.scroll_into_view(index))
}

// ---- what .NET reads back -----------------------------------------------------------------------

/// The elements with subscriptions, the templates and the lists of items that are alive.
pub(crate) fn alive() -> (usize, usize, usize) {
    (SUBSCRIPTIONS.with(|all| all.borrow().len()), TEMPLATES.with(Cell::get), ITEMS.with(|all| all.borrow().len()))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use ferroui_capi::{ferro_create, ferro_init, ferro_retain, ferro_type_id};

    /// An object of a class of .NET, as `ferro_dotnet_make` gives it.
    pub(crate) struct Element {
        pub(crate) object: Ref<FerroObject>,
        pub(crate) data: usize,
        pub(crate) handle: FerroHandle,
    }

    impl Element {
        pub(crate) fn at(&self) -> *const FerroObject {
            &*self.object
        }

        /// .NET lets go of it. The object lives on as long as this has it.
        pub(crate) fn release(&self) {
            // SAFETY: one handle and its object.
            assert_eq!(unsafe { crate::ferro_dotnet_batch_release(&self.handle, &(self.data as *mut c_void), 1) }, 1);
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
        ferro_dotnet_type(unsafe { ferro_type_id(name.as_ptr().cast(), name.len() as i64) })
    }

    /// A class of .NET that derives from the one of FerroUI named `base`, and whose objects override the members of `hooks`.
    pub(crate) fn class(base: &str, hooks: u32) -> *const TypeInfo {
        let name = format!("Net{base}{hooks}");
        // SAFETY: the name has its length, and the types are those this module gave.
        unsafe {
            let class = ferro_dotnet_class(name.as_ptr(), name.len() as i32, type_named(base));
            ferro_dotnet_class_hooks(class, hooks);
            class
        }
    }

    /// An object of a class of .NET. No two have the same number for the object of .NET.
    pub(crate) fn make(class: *const TypeInfo) -> Element {
        ferroui_base::ferro_thread_local! { static NEXT: Cell<usize> = const { Cell::new(1 << 20) }; }
        let mut made = MaybeUninit::<Made>::uninit();
        let data = NEXT.with(|next| next.replace(next.get() + 8));
        // SAFETY: there is room for one, which is written, and its handle keeps the object.
        unsafe {
            assert_eq!(ferro_dotnet_make(class, 1, made.as_mut_ptr()), 1);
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

    ferroui_base::ferro_thread_local! {
        /// How often an item was looked for among all.
        pub(super) static SEARCHES: Cell<usize> = const { Cell::new(0) };
    }

    /// The items of a list that came one by one, at the front or at the end, are found beside each other: none is looked for among all but the first.
    #[test]
    fn items_that_came_one_by_one_are_found_beside_each_other() {
        const OWNER: usize = 0x10;
        for is_front in [true, false] {
            let tokens = FerroList::new();
            for number in 0..100 {
                tokens.insert(if is_front { 0 } else { number }, ManagedItem { id: 1_000 + number as i64 * 3, owner: OWNER });
            }
            ITEMS.with(|items| items.borrow_mut().insert(OWNER, Items { tokens: Rc::new(tokens), list: LIST_OF_OBJECTS, is_ahead: false }));
            let all = items_of(OWNER).unwrap().snapshot();
            LAST_PLACE.with(|place| place.set(50));
            SEARCHES.with(|searches| searches.set(0));
            for (index, item) in all.iter().enumerate().chain(all.iter().enumerate().rev()) {
                assert_eq!(item.index(), Some(index as i32));
            }
            assert_eq!(SEARCHES.with(Cell::get), 1);
        }
        ITEMS.with(|items| items.borrow_mut().remove(&OWNER));
    }

    /// Called by the test of what needs the UI thread.
    pub(crate) fn the_second_object_of_an_element_stays_when_the_first_is_released() {
        assert_eq!(ferro_init(), FERRO_OK);
        // SAFETY: the name has its length.
        let element = ferro_create(unsafe { ferro_type_id(c"Border".as_ptr(), 6) });
        let (first, second) = (8 as *mut c_void, 16 as *mut c_void);
        assert_eq!(ferro_dotnet_managed_attach(element, first, 0), FERRO_OK);
        assert_eq!(ferro_retain(element), FERRO_OK);
        // The first object is gone, and .NET asks for the element again before the release of the first is drained.
        assert_eq!(ferro_dotnet_managed_attach(element, second, 0), FERRO_OK);
        // SAFETY: one handle and its object.
        assert_eq!(unsafe { crate::ferro_dotnet_batch_release(&element, &first, 1) }, 1);
        assert_eq!(ferro_dotnet_managed_data(element), second);
        let object = object_of(element).unwrap();
        // SAFETY: as above.
        assert_eq!(unsafe { crate::ferro_dotnet_batch_release(&element, &second, 1) }, 1);
        assert!(record_of(&object).is_none());
    }

    ferroui_base::ferro_thread_local! {
        static TOLD: RefCell<Vec<(usize, i32)>> = const { RefCell::new(Vec::new()) };
        static SCROLLED: RefCell<Vec<(usize, f64)>> = const { RefCell::new(Vec::new()) };
    }

    unsafe extern "C" fn tell_scrolled(data: *mut c_void, _: f64, y: f64, _: f64, _: f64, _: f64, _: f64) {
        SCROLLED.with(|scrolled| scrolled.borrow_mut().push((data as usize, y)));
    }

    /// The handlers that stay with an element are added once, however many objects of .NET it has one after another. Called by the test of what needs the UI thread.
    pub(crate) fn an_element_is_connected_once() {
        use ferroui_base::Vector;
        use ferroui_controls::{ScrollChangedEventArgs, ScrollViewer};
        assert_eq!(ferro_init(), FERRO_OK);
        let calls = ManagedCallbacks { scroll_changed: tell_scrolled, ..ManagedCallbacks::none() };
        // SAFETY: the table lives through the call.
        assert_eq!(unsafe { ferro_dotnet_managed_callbacks(&calls) }, FERRO_OK);
        let viewer = ScrollViewer::new();
        let scroll = || {
            viewer.raise_event(&ScrollChangedEventArgs::new(Vector::default(), Vector::new(0.0, 1.0), Vector::default()));
            SCROLLED.with(RefCell::take)
        };
        for data in [8_usize, 16, 24] {
            let handle = ferroui_capi::handle_of(viewer.clone().upcast()).unwrap();
            assert_eq!(ferro_dotnet_managed_attach(handle, data as *mut c_void, 0), FERRO_OK);
            assert_eq!(scroll(), [(data, 1.0)]);
            // More members are asked for later: it is still connected.
            assert_eq!(ferro_dotnet_managed_attach(handle, data as *mut c_void, HOOK_TREES), FERRO_OK);
            assert_eq!(scroll(), [(data, 1.0)]);
            // SAFETY: one handle and its object.
            assert_eq!(unsafe { crate::ferro_dotnet_batch_release(&handle, &(data as *mut c_void), 1) }, 1);
            assert!(scroll().is_empty(), ".NET has no object for it");
        }
    }

    unsafe extern "C" fn tell_member(data: *mut c_void, member: i32) {
        TOLD.with(|told| told.borrow_mut().push((data as usize, member)));
    }

    /// Called by the test of what needs the UI thread.
    pub(crate) fn an_event_is_told_from_its_first_handler_on() {
        use crate::managed_events::MEMBER_SCROLL_BAR_SCROLL;
        use ferroui_controls::primitives::{ScrollBar, ScrollEventType};
        assert_eq!(ferro_init(), FERRO_OK);
        let calls = ManagedCallbacks { member: tell_member, ..ManagedCallbacks::none() };
        // SAFETY: the table lives through the call.
        assert_eq!(unsafe { ferro_dotnet_managed_callbacks(&calls) }, FERRO_OK);
        let scrolls = |bar: &Element| bar.object.downcast_ref::<ScrollBar>().unwrap().on_scroll(ScrollEventType::SmallIncrement);
        let told = || TOLD.with(RefCell::take);
        let (bar, other) = (make(class("ScrollBar", 0)), make(class("Border", 0)));
        scrolls(&bar);
        assert!(told().is_empty(), "nobody hears it");
        for _ in 0..2 {
            assert_eq!(ferro_dotnet_hear_signal(bar.handle, MEMBER_SCROLL_BAR_SCROLL), FERRO_OK);
        }
        scrolls(&bar);
        assert_eq!(told(), [(bar.data, MEMBER_SCROLL_BAR_SCROLL | (ScrollEventType::SmallIncrement as i32) << 16)], "once, however many hear it");
        // An event of another class is none of this object.
        assert_eq!(ferro_dotnet_hear_signal(other.handle, MEMBER_SCROLL_BAR_SCROLL), FERRO_OK);
        assert!(SUBSCRIPTIONS.with(|all| !all.borrow().contains_key(&address_of(&other.object))));
        bar.release();
        scrolls(&bar);
        assert!(told().is_empty(), ".NET has let go of it");
        other.release();
    }
}
