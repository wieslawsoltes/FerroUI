//! The trees of the elements. There is one of each, that of FerroUI: .NET reads who is above an element and who is below it in the memory of
//! the elements ([`ferro_dotnet_tree_places`]), and keeps a list of the children only where somebody asked for one. What happens in a
//! tree .NET hears where its class overrides the member for that, or somebody listens (`HOOK_TREES`).

use crate::managed::{callbacks, class_of, know_due, leaf, managed_of, number_of, original_table, peer_data, status_of, Addresses, Made};
use crate::managed_calls::{HOOK_PLACES, HOOK_ROOT};
use crate::records::{record_of, Record};
use ferroui_base::collections::{FerroList, ListView, NotifyCollectionChangedAction, NotifyCollectionChangedEventArgs};
use ferroui_base::interactivity::Interactive;
use ferroui_base::language_binding::{Marks, TreePlaces};
use ferroui_base::layout::Layoutable;
use ferroui_base::logical_tree::LogicalTreeAttachmentEventArgs;
use ferroui_base::utilities::WeakEventSender;
use ferroui_base::{BoxedValue, FerroObject, FerroProperty, FerroPropertyChangedEventArgs, ObjectType, Ref, StyledElement, TypeInfo, Upcast, Visual, VisualTreeAttachmentEventArgs};
use ferroui_capi::{FerroStatus, FERRO_INVALID_VALUE, FERRO_OK, FERRO_TYPE_MISMATCH};
use ferroui_controls::documents::{Inline, InlineCollection, Span};
use ferroui_controls::presenters::ContentPresenter;
use ferroui_controls::{CalendarDatePicker, ColumnDefinition, Control, Grid, ItemsControl, Panel, RowDefinition, TableView, TableViewColumn, TextBlock, TopLevel, VirtualizingPanel};
use std::cell::Cell;
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::atomic::{AtomicU8, Ordering};

/// Which direct place properties somebody in .NET listens to on every object (bit 0 `Parent`, bit 1 `TemplatedParent`, bit 2 `VisualParent`).
static GLOBAL_PLACES: AtomicU8 = AtomicU8::new(0);

/// Somebody in .NET hears the changes of a direct place property on every object from now on (bit 0 `Parent`, bit 1 `TemplatedParent`, bit 2 `VisualParent`). Any thread.
#[no_mangle]
pub extern "C" fn ferro_dotnet_hear_place(which: u32) {
    GLOBAL_PLACES.fetch_or(which as u8 & 7, Ordering::SeqCst);
}

// What an element has above it (`FerroTree` in .NET, which `enums` in `bridge.json` writes from here to the last). The parents and the logical root
// are words of an element, which .NET reads.
pub(crate) const PARENT: i32 = 0;
pub(crate) const VISUAL_PARENT: i32 = 1;
pub(crate) const TEMPLATED_PARENT: i32 = 2;
const INHERITANCE_PARENT: i32 = 3;
#[cfg(test)]
const LOGICAL_ROOT: i32 = 4;
const VISUAL_ROOT: i32 = 5;
const INTERACTIVE_PARENT: i32 = 6;
// What an items control shows its items with.
const ITEMS_PRESENTER: i32 = 7;
const ITEMS_PANEL: i32 = 8;
// Whose items a panel shows that makes only the containers that are seen.
const ITEMS_CONTROL: i32 = 9;
// The calendar of a picker of dates, whose dates are its own.
const CALENDAR: i32 = 10;

// The lists of what is below it (`FerroBelow` in .NET, to the last below).
const LOGICAL_CHILDREN: i32 = 0;
pub(crate) const VISUAL_CHILDREN: i32 = 1;
pub(crate) const PANEL_CHILDREN: i32 = 2;
const COLUMNS: i32 = 3;
const ROWS: i32 = 4;
const INLINES: i32 = 5;
// Lists of a control that are not all of its children (`managed_lists.rs`).
pub(crate) const PRIMARY_COMMANDS: i32 = 6;
pub(crate) const SECONDARY_COMMANDS: i32 = 7;
pub(crate) const SHOWN_COMMANDS: i32 = 8;
pub(crate) const OVERFLOW_COMMANDS: i32 = 9;
pub(crate) const OPENED_POPUPS: i32 = 10;
pub(crate) const PAGES: i32 = 11;
pub(crate) const MODAL_PAGES: i32 = 12;
const TABLE_COLUMNS: i32 = 13;
pub(crate) const GIVEN_PAGES: i32 = 14;
// The items FerroUI put into a control or a menu itself, as a theme does.
pub(crate) const OWN_ITEMS: i32 = 15;
// The inlines of a text block, and the items, that somebody asked for: where nobody did there are none yet, and who only reads makes no list.
const KNOWN_INLINES: i32 = 16;
pub(crate) const KNOWN_ITEMS: i32 = 17;

// What happens to it (`tree` in `bridge.json`).
const ATTACHED: i32 = 0;
const DETACHED: i32 = 1;
const ATTACHED_VISUAL: i32 = 2;
const DETACHED_VISUAL: i32 = 3;
const INITIALIZED: i32 = 4;
const PLACED: i32 = 5;
const CHILD: i32 = 8;
pub(crate) const DATA_CONTEXT_BEGINS: i32 = 9;
pub(crate) const DATA_CONTEXT_ENDS: i32 = 10;
/// The updates of a selecting control are over, for which .NET waited (`Record::updates`).
pub(crate) const UPDATED: i32 = 11;
/// A window is open.
pub(crate) const OPENED: i32 = 12;

/// There is an element, and .NET has no object for it.
const UNKNOWN: isize = 1;

/// Where .NET reads how many elements wait for its collector, and behind it how many may until it asks for a collection: it writes the largest
/// number there once it did.
#[no_mangle]
pub extern "C" fn ferro_dotnet_left() -> *mut i32 {
    crate::records::WAITING.as_ptr().cast::<i32>().cast_mut()
}

fn is_root(object: &FerroObject) -> bool {
    record_of(object).is_some_and(|record| record.hooks() & HOOK_ROOT != 0)
}

/// Whether nothing of .NET is above an element but what .NET put it into. FerroUI has a window in a host, whose logical parent is the window.
fn is_top(object: &FerroObject) -> bool {
    is_root(object) || object.is::<TopLevel>()
}

/// Whether .NET made an object. One FerroUI made is not of .NET when .NET has an object for it.
pub(crate) fn is_of_net(object: &FerroObject) -> bool {
    class_of(object).is_some()
}

/// An element of .NET is the root of the tree below it.
pub(crate) fn make_root(object: &FerroObject) {
    crate::store::tls().has_roots.set(true);
    if let Some(element) = object.downcast_ref::<StyledElement>() {
        element.become_logical_root();
    }
}

/// The root of the visual tree of an element: one of .NET in a window of FerroUI is the root of what is in it.
pub(crate) fn visual_root(visual: &Visual) -> Option<Ref<Visual>> {
    if crate::store::tls().has_roots.get() {
        let mut at = Some(visual.to_ref());
        while let Some(visual) = at {
            if is_root((*visual).upcast()) {
                return Some(visual);
            }
            at = visual.visual_parent();
        }
    }
    visual.visual_root().map(top_of)
}

/// The window of a visual root: FerroUI has it in a host, which .NET does not know.
fn top_of(root: Ref<Visual>) -> Ref<Visual> {
    if is_of_net((*root).upcast()) {
        return root;
    }
    root.parent().and_then(|parent| parent.cast::<TopLevel>()).map_or(root, Ref::upcast)
}

/// Where .NET reads the trees in an element.
#[no_mangle]
pub extern "C" fn ferro_dotnet_tree_places() -> TreePlaces {
    TreePlaces::ALL
}

fn above(object: &FerroObject, what: i32) -> Option<Ref<FerroObject>> {
    match what {
        PARENT => object.downcast_ref::<StyledElement>()?.parent().map(Ref::upcast),
        VISUAL_PARENT => object.downcast_ref::<Visual>()?.visual_parent().map(Ref::upcast),
        TEMPLATED_PARENT => object.downcast_ref::<StyledElement>()?.templated_parent(),
        INHERITANCE_PARENT => object.inheritance_parent(),
        VISUAL_ROOT => visual_root(object.downcast_ref::<Visual>()?).map(Ref::upcast),
        INTERACTIVE_PARENT => object.downcast_ref::<Interactive>()?.interactive_parent().map(Ref::upcast),
        ITEMS_PRESENTER => object.downcast_ref::<ItemsControl>()?.presenter().map(Ref::upcast),
        ITEMS_PANEL => object.downcast_ref::<ItemsControl>()?.items_panel_root().map(Ref::upcast),
        ITEMS_CONTROL => object.downcast_ref::<VirtualizingPanel>()?.items_control().map(Ref::upcast),
        CALENDAR => object.downcast_ref::<CalendarDatePicker>()?.template_calendar().map(Ref::upcast),
        _ => None,
    }
}

/// [`above`] as .NET has it: of a root of .NET nothing is above but what .NET put it into.
pub(crate) fn above_in_net(object: &FerroObject, what: i32) -> Option<Ref<FerroObject>> {
    let found = above(object, what)?;
    // Most of what is above an element is of .NET, so that is asked first.
    let is_hidden = !is_of_net(&found) && matches!(what, PARENT | VISUAL_PARENT | INTERACTIVE_PARENT) && is_top(object);
    (!is_hidden).then_some(found)
}

/// What the object of .NET has found above an element is not there any more.
pub(crate) fn moved(element: &StyledElement) {
    if let Some((data, calls)) = peer_data(element.upcast()).zip(callbacks()) {
        // SAFETY: .NET gave the function and the data for this object.
        unsafe { (calls.moved)(data) };
    }
}

/// The .NET object of an object, `UNKNOWN` without one.
fn data_or_unknown(object: &FerroObject) -> isize {
    record_of(object).map(|record| record.data.get() as isize).filter(|data| *data != 0).unwrap_or(UNKNOWN)
}

/// The address of what an element has above it for .NET, null for none. .NET asks for what is no word of the element: 3 whose values it
/// inherits, 5 the root of its visual tree, 6 where its events go next, 7 and 8 what an items control shows its items with, 9 whose items a panel shows. It reads, and
/// calls nobody; UI thread only.
///
/// # Safety
/// `object` is the address of an object.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_above(object: *const FerroObject, what: i32) -> *const FerroObject {
    let _leaf = leaf();
    // SAFETY: the caller's.
    above_in_net(unsafe { &*object }, what).map_or(std::ptr::null(), |found| &*found)
}

/// A way down a tree: each element comes before those below it. It reads the lists where they are ([`ListView`]) and holds nothing, as nothing changes one
/// meanwhile.
struct Down {
    /// Where an element has its list.
    word: usize,
    /// The next child to go on with, and how many there are from it on, for each element on the way.
    way: Vec<(*const u8, u32)>,
    at: *const FerroObject,
}

impl Down {
    /// What is below an element; nothing for an object that has no place in the tree.
    fn new(object: &FerroObject, is_visual: bool) -> Self {
        Self::after(object, &[], is_visual)
    }

    /// What comes after an element on a way: what is below it, and then what is left of each step of the way, the last one first.
    fn after(object: &FerroObject, steps: &[WayStep], is_visual: bool) -> Self {
        let word = if is_visual { TreePlaces::ALL.visual_children } else { TreePlaces::ALL.logical_children } as usize;
        let mut down = Self { word, way: Vec::with_capacity(32), at: std::ptr::null() };
        // SAFETY: a step is at an element of the tree, and what has a place is one.
        unsafe {
            steps.iter().for_each(|step| down.enter(step.element, step.next));
            if object.is::<StyledElement>() && (!is_visual || object.is::<Visual>()) {
                down.enter(object, 0);
            }
        }
        down
    }

    /// # Safety
    /// `element` is the address of an element, of a visual for the visual tree.
    unsafe fn enter(&mut self, element: *const FerroObject, from: u32) {
        // SAFETY: an element has the word, which is 0 before it has a list, and a list its view and as many references as that says.
        unsafe {
            let list = element.byte_add(self.word).cast::<*const u8>().read();
            if list.is_null() {
                return;
            }
            let view = &*list.byte_add(TreePlaces::ALL.object as usize).cast::<ListView>();
            if view.count.get() > from {
                self.way.push((view.items.get().byte_add(from as usize * TreePlaces::ALL.child as usize), view.count.get() - from));
            }
        }
    }
}

impl Iterator for Down {
    type Item = *const FerroObject;

    #[inline]
    fn next(&mut self) -> Option<*const FerroObject> {
        if !self.at.is_null() {
            // SAFETY: it is an element of the tree.
            unsafe { self.enter(self.at, 0) };
        }
        let last = self.way.last_mut()?;
        // SAFETY: there is one, which the list has.
        unsafe {
            self.at = last.0.cast::<*const u8>().read().byte_add(TreePlaces::ALL.object as usize).cast();
            if last.1 > 1 {
                *last = (last.0.byte_add(TreePlaces::ALL.child as usize), last.1 - 1);
            } else {
                self.way.pop();
            }
        }
        Some(self.at)
    }
}

/// The address of the first element of a class below another one, in the visual tree or in the logical one, null for none: each element comes
/// before those below it. It reads the lists where they are, as nothing changes one meanwhile, and calls nobody; UI thread only.
///
/// # Safety
/// `object` is the address of an object, and `class` a type this library gave.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_tree_find(object: *const FerroObject, is_visual: bool, class: *const TypeInfo) -> *const FerroObject {
    let _leaf = leaf();
    // SAFETY: the caller's.
    let (from, class) = unsafe { (&*object, &*class) };
    // SAFETY: what is on the way is in a list.
    Down::new(from, is_visual).find(|element| class.is_assignable_from(unsafe { &**element }.get_type())).unwrap_or(std::ptr::null())
}

/// The .NET object of the element .NET made that is the nearest around one FerroUI made: that one keeps what .NET has for the other. 0 for
/// none. It reads, and calls nobody; UI thread only.
///
/// # Safety
/// `object` is the address of an object.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_owner_of(object: *const FerroObject) -> isize {
    let _leaf = leaf();
    // SAFETY: the caller's.
    owner_of(unsafe { &*object })
}

fn owner_of(object: &FerroObject) -> isize {
    owner_beside(object, &mut (std::ptr::null(), 0))
}

/// As [`owner_of`], for one element after the other of a tree: most have the same one around them that is no element of .NET, which `known` has with what is around that.
fn owner_beside(object: &FerroObject, known: &mut (*const FerroObject, isize)) -> isize {
    const AT: TreePlaces = TreePlaces::ALL;
    let (mut at, mut first): (_, *const FerroObject) = (object, std::ptr::null());
    let mut owner = 0;
    while at.is::<StyledElement>() {
        // SAFETY: an element has the words, and a visual that of the visual tree. Nothing changes a tree meanwhile.
        let next = unsafe {
            // The host of a window is around it, and its logical parent is the window.
            let is_in_visual = || at.is::<Visual>() && !at.is::<TopLevel>();
            let around = word_above(at, AT.templated_parent).or_else(|| is_in_visual().then(|| word_above(at, AT.visual_parent)).flatten());
            around.or_else(|| word_above(at, AT.parent))
        };
        let Some(next) = next else { break };
        if is_of_net(next) {
            owner = data_or_unknown(next);
            break;
        }
        if first.is_null() {
            first = std::ptr::from_ref(next);
            if first == known.0 {
                return known.1;
            }
        }
        at = next;
    }
    if !first.is_null() {
        *known = (first, owner);
    }
    owner
}

/// What an element has above it by one of its words ([`TreePlaces`]), without a reference of its own: none for one that is gone.
///
/// # Safety
/// The object has the word, and what it refers to is held as long as it is used.
unsafe fn word_above(object: &FerroObject, place: u32) -> Option<&FerroObject> {
    // SAFETY: the caller's. A weak reference keeps the counts, the first of which is 0 for an object that is gone.
    unsafe {
        let counts = std::ptr::from_ref(object).byte_add(place as usize).cast::<*const u8>().read();
        (!counts.is_null() && counts.cast::<usize>().read() != 0).then(|| &*counts.byte_add(TreePlaces::ALL.object as usize).cast::<FerroObject>())
    }
}

/// What .NET has to know to make its object for one of FerroUI, beside what [`Made`] says.
#[repr(C)]
pub struct Taken {
    /// The number of its type, as `ferro_type_of` gives it.
    pub class: i64,
    /// The object that keeps the one .NET makes ([`ferro_dotnet_owner_of`]).
    pub owner: isize,
}

/// Where a way down a tree is: at an element, and at the place of its next child to go on with.
#[repr(C)]
pub struct WayStep {
    pub element: *const FerroObject,
    pub next: u32,
}

/// How many objects .NET takes at most with one call.
const AT_ONCE: usize = 64;

/// Makes the object at an address ready for the one .NET makes for it, and as many more as there is room for of those that come after it on a way down the
/// tree and have none: `way` has the `steps` of that way, each below the one before, and the last one has the object as a child. Each gets its handle with one
/// more reference, and its record with a weak `GCHandle` nobody uses, or without one where .NET makes it; it tells .NET what happens to it from now on, and
/// `hooks` are the members .NET hears.
/// When it has made its objects, .NET adds them to those it looks at ([`ferro_dotnet_elements_made`](crate::managed_collected::ferro_dotnet_elements_made)).
/// One it asks for again until then has the same handle and the same weak one.
/// How many there are: 0 for an object .NET can not hear, and for none. UI thread only.
///
/// # Safety
/// `object` is the address of an object or null, and `way` has `steps` of elements; `made` and `taken` have `room`, one at least, or are null.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_take(object: *const FerroObject, way: *const WayStep, steps: i32, is_visual: bool, hooks: u32, made: *mut Made, taken: *mut Taken, room: i32) -> i32 {
    if object.is_null() || made.is_null() || taken.is_null() {
        return 0;
    }
    // SAFETY: the caller's.
    let first = unsafe { &*object };
    if let Some((record, handle)) = record_of(first).filter(|record| record.is_due()).and_then(|record| Some((record, ferroui_capi::known_handle(first)?))) {
        // Who is about to make it holds it.
        // SAFETY: as above.
        unsafe {
            made.write(Made { object, record, handle });
            taken.write(Taken { class: number_of(first, handle), owner: owner_of(first) });
        }
        return 1;
    }
    let (room, mut count) = (room.clamp(1, AT_ONCE as i32) as usize, 1);
    // SAFETY: the caller's; the objects are those of the trees, nothing here changes one, and as many are written as this says, each with its record, which lives
    // as long as the process.
    let new = unsafe {
        let put = |at, object| made.add(at).write(Made { object, record: std::ptr::null(), handle: 0 });
        put(0, object);
        if room > 1 && steps > 0 {
            // Few are passed that have one, so that no call goes through a tree for the last ones.
            let others = Down::after(first, std::slice::from_raw_parts(way, steps as usize), is_visual).take(4 * room).filter(|place| record_of(&**place).is_none_or(|record| record.data.get().is_null()));
            for place in others.take(room - 1) {
                // An element may be in two lists of the logical tree.
                if is_visual || !std::slice::from_raw_parts(made, count).iter().any(|one| std::ptr::eq(one.object, place)) {
                    put(count, place);
                    count += 1;
                }
            }
        }
        let new = std::slice::from_raw_parts_mut(made, count);
        let count = know_due(new, hooks);
        &new[..count]
    };
    let mut known = (std::ptr::null(), 0);
    for (at, one) in new.iter().enumerate() {
        // SAFETY: as above.
        unsafe { taken.add(at).write(Taken { class: number_of(&*one.object, one.handle), owner: owner_beside(&*one.object, &mut known) }) };
    }
    crate::managed_released::give_unused(new);
    new.len() as i32
}

/// A child for .NET: its object, 1 without one, and where it is.
#[repr(C)]
pub struct TreeChild {
    pub data: isize,
    pub place: *const c_void,
}

/// A list of children that one class of elements has, which only a program with that class knows ([`crate::class_parts`]).
pub(crate) trait ChildList {
    /// Writes the children from the place `from` on, `room` of them at most, and answers how many there are.
    ///
    /// # Safety
    /// `children` has room for `room`.
    unsafe fn give(&self, from: usize, children: *mut TreeChild, room: usize) -> i32;

    /// Changes the list as [`ferro_dotnet_tree_change`] says. All of `gone` and `came` are objects.
    fn change(&self, object: &FerroObject, at: i32, gone: &[*const FerroObject], came: &[*const FerroObject]) -> Result<FerroStatus, FerroStatus>;

    fn move_children(&self, from: usize, count: usize, to: usize);

    /// Has FerroUI tell .NET the changes ([`ferro_dotnet_tree_watch`]), where nothing else of the class does.
    fn watch(&self, _object: &FerroObject, _which: i32) {}
}

impl<T: ObjectType + Upcast<FerroObject>> ChildList for FerroList<Ref<T>> {
    unsafe fn give(&self, from: usize, children: *mut TreeChild, room: usize) -> i32 {
        // SAFETY: the caller's.
        unsafe { give_children(Some(self.snapshot()), from, children, room) }
    }

    fn change(&self, object: &FerroObject, at: i32, gone: &[*const FerroObject], came: &[*const FerroObject]) -> Result<FerroStatus, FerroStatus> {
        change_of(object, self, at, gone, came)
    }

    fn move_children(&self, from: usize, count: usize, to: usize) {
        self.move_range(from, count, to);
    }

    fn watch(&self, object: &FerroObject, which: i32) {
        watch(object, self, which, |_| true);
    }
}

/// The items a control or a menu has itself: .NET has the elements among them.
impl ChildList for FerroList<Option<BoxedValue>> {
    unsafe fn give(&self, from: usize, children: *mut TreeChild, room: usize) -> i32 {
        let elements = self.snapshot().iter().filter_map(element_of).collect();
        // SAFETY: the caller's.
        unsafe { give_children(Some(Rc::new(elements)), from, children, room) }
    }

    fn change(&self, object: &FerroObject, at: i32, gone: &[*const FerroObject], came: &[*const FerroObject]) -> Result<FerroStatus, FerroStatus> {
        let coming = coming::<Control>(object, came)?.into_iter().map(|control| Some(Control::boxed(control))).collect();
        let at = usize::try_from(at).ok().and_then(|at| item_at(self, at)).map_or(i32::MAX, |at| at as i32);
        Ok(status_of(|| change(self, at, gone, coming, |item| element_of(item).map_or(std::ptr::null(), |element| place_of(&element)), |_| {})))
    }

    fn move_children(&self, from: usize, count: usize, to: usize) {
        // One after the other: what is no element may be between them, and stays.
        for moved in 0..count {
            let (from, to) = if to > from { (from, to) } else { (from + moved, to + moved) };
            if let (Some(from), Some(to)) = (item_at(self, from), item_at(self, to)) {
                self.move_range(from, 1, to);
            }
        }
    }

    fn watch(&self, object: &FerroObject, which: i32) {
        // The places are those among the elements only where there is nothing else.
        watch(object, self, which, |items| items.snapshot().iter().all(|item| element_of(item).is_some()));
    }
}

/// The place in a list of items of the element that is at `at` among the elements.
fn item_at(items: &FerroList<Option<BoxedValue>>, at: usize) -> Option<usize> {
    items.snapshot().iter().enumerate().filter(|(_, item)| element_of(item).is_some()).nth(at).map(|(place, _)| place)
}

/// The control an item is.
fn element_of(item: &Option<BoxedValue>) -> Option<Ref<Control>> {
    Control::from_boxed(item.as_ref()?)
}

fn place_of<T: ObjectType + Upcast<FerroObject>>(child: &Ref<T>) -> *const FerroObject {
    std::ptr::from_ref((**child).upcast())
}

/// The inlines of a text block, of which .NET knows from now on: a new text takes them away at once. .NET has given the texts it wrote before.
pub(crate) fn lists_of_block(object: &FerroObject, which: i32, with: &mut dyn FnMut(&dyn ChildList)) {
    let Some(block) = object.downcast_ref::<TextBlock>().filter(|_| matches!(which, INLINES | KNOWN_INLINES)) else { return };
    if which == INLINES {
        crate::changes::take();
        // It makes its list when it is asked for it, and tells the change. One whose list was taken away gets another.
        if block.inlines().is_none() {
            block.set_inlines(Some(InlineCollection::new()));
        }
    }
    if let Some(record) = record_of(object) {
        record.add_watch(Marks::of(TextBlock::text_property().id()));
    }
    if let Some(inlines) = ferroui_controls::language_binding::known_inlines(block) {
        let inlines: &FerroList<Ref<Inline>> = &inlines;
        with(inlines);
    }
}

/// The inlines of a span.
pub(crate) fn lists_of_span(object: &FerroObject, which: i32, with: &mut dyn FnMut(&dyn ChildList)) {
    if let Some(span) = object.downcast_ref::<Span>().filter(|_| matches!(which, INLINES | KNOWN_INLINES)) {
        let inlines: &FerroList<Ref<Inline>> = &span.inlines();
        with(inlines);
    }
}

/// The lists of a grid, by their numbers.
pub(crate) fn lists_of_grid(object: &FerroObject, which: i32, with: &mut dyn FnMut(&dyn ChildList)) {
    let Some(grid) = object.downcast_ref::<Grid>() else { return };
    if which == COLUMNS {
        let columns: &FerroList<Ref<ColumnDefinition>> = &grid.column_definitions();
        with(columns);
    } else if which == ROWS {
        let rows: &FerroList<Ref<RowDefinition>> = &grid.row_definitions();
        with(rows);
    }
}

/// The columns of a table.
pub(crate) fn lists_of_table(object: &FerroObject, which: i32, with: &mut dyn FnMut(&dyn ChildList)) {
    if let Some(table) = object.downcast_ref::<TableView>().filter(|_| which == TABLE_COLUMNS) {
        let columns: &FerroList<Ref<TableViewColumn>> = &table.columns();
        with(columns);
    }
}

/// Writes the children of a list for .NET.
///
/// # Safety
/// `children` has room for `room`.
pub(crate) unsafe fn give_children<T: ObjectType + Upcast<FerroObject>>(all: Option<Rc<Vec<Ref<T>>>>, from: usize, children: *mut TreeChild, room: usize) -> i32 {
    let Some(all) = all else { return 0 };
    for (at, child) in all.iter().skip(from).take(room).enumerate() {
        let child: &FerroObject = (**child).upcast();
        // SAFETY: the caller's.
        unsafe { children.add(at).write(TreeChild { data: data_or_unknown(child), place: std::ptr::from_ref(child).cast() }) };
    }
    all.len() as i32
}

/// Those that come, of the class of the list.
pub(crate) fn coming<T: ObjectType>(object: &FerroObject, came: &[*const FerroObject]) -> Result<Vec<Ref<T>>, FerroStatus> {
    came.iter()
        .map(|child| {
            // SAFETY: the caller's.
            let child = unsafe { &**child };
            let has_children = child.downcast_ref::<Visual>().is_some_and(|visual| visual.visual_children_count() > 0);
            // One without children is above nobody.
            if std::ptr::eq(object, child) || has_children && is_in(object, child) {
                return Err(FERRO_INVALID_VALUE);
            }
            child.to_ref().cast::<T>().ok_or(FERRO_TYPE_MISMATCH)
        })
        .collect()
}

/// `place` is the address of a child in the list, null for what is no element; those that come are.
fn change<I: Clone + 'static>(list: &FerroList<I>, at: i32, gone: &[*const FerroObject], mut coming: Vec<I>, place: impl Fn(&I) -> *const FerroObject, refuse: impl Fn(&I)) {
    let at = usize::try_from(at).unwrap_or(usize::MAX);
    if !gone.is_empty() {
        let known = list.snapshot();
        let is_there = known.get(at..at.saturating_add(gone.len())).is_some_and(|there| there.iter().map(&place).eq(gone.iter().copied()));
        drop(known);
        if is_there {
            list.remove_range(at, gone.len());
        } else {
            // They are found by one look over the list. Those beside each other go at once, the last ones first, as from a list of the original.
            let many: Addresses<()> = if gone.len() > 8 { gone.iter().map(|child| (child.addr(), ())).collect() } else { Addresses::default() };
            let goes = |child: &I| if many.is_empty() { gone.contains(&place(child)) } else { many.contains_key(&place(child).addr()) };
            let last_of = |end: usize| {
                let there = list.snapshot();
                let there = &there[..end.min(there.len())];
                let last = there.iter().rposition(goes)?;
                Some((there[..last].iter().rposition(|child| !goes(child)).map_or(0, |stays| stays + 1), last))
            };
            let mut end = list.count();
            while let Some((first, last)) = last_of(end) {
                list.remove_range(first, last - first + 1);
                end = first;
            }
        }
    }
    for child in &coming {
        // SAFETY: one that comes is an element, which the list of those has.
        leave_host(unsafe { &*place(child) });
        ferroui_base::unless_refused!(refuse(child), return);
    }
    if coming.len() == 1 {
        list.insert(at.min(list.count()), coming.remove(0));
    } else if !coming.is_empty() {
        list.insert_range(at.min(list.count()), coming);
    }
}

pub(crate) fn change_of<T: ObjectType + Upcast<FerroObject>>(object: &FerroObject, list: &FerroList<Ref<T>>, at: i32, gone: &[*const FerroObject], came: &[*const FerroObject]) -> Result<FerroStatus, FerroStatus> {
    if gone.is_empty() && came.len() == 1 {
        // SAFETY: the caller's.
        let child = unsafe { &*came[0] };
        let has_children = child.downcast_ref::<Visual>().is_some_and(|visual| visual.visual_children_count() > 0);
        if std::ptr::eq(object, child) || has_children && is_in(object, child) {
            return Err(FERRO_INVALID_VALUE);
        }
        let one = child.to_ref().cast::<T>().ok_or(FERRO_TYPE_MISMATCH)?;
        let at = usize::try_from(at).unwrap_or(usize::MAX);
        return Ok(status_of(|| {
            leave_host(child);
            list.insert(at.min(list.count()), one);
        }));
    }
    let coming = coming(object, came)?;
    Ok(status_of(|| change(list, at, gone, coming, place_of, |_| {})))
}

/// Writes `room` children of an element from `from` on, of the list `which` (0 logical, 1 visual, 2 those of a panel, 3 the columns and 4
/// the rows of a grid, 5 the inlines of a text block or of a span, 8 the commands a command bar shows and 9 those in its overflow, 10 the
/// popups that are open in a window, 11 the pages of a navigation page and 12 those over all, 13 the columns of a table view, 15 the items FerroUI
/// put into a control or a menu itself), and returns how many the list has. It reads, and calls nobody; UI thread only.
///
/// # Safety
/// `object` is the address of an object; `children` has room for `room`.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_tree_children(object: *const FerroObject, which: i32, from: i32, children: *mut TreeChild, room: i32) -> i32 {
    let _leaf = leaf();
    // SAFETY: the caller's.
    let object = unsafe { &*object };
    let (from, room) = (from as usize, room as usize);
    // SAFETY: the caller's.
    unsafe {
        match which {
            LOGICAL_CHILDREN => give_children(object.downcast_ref::<StyledElement>().and_then(StyledElement::logical_children_snapshot), from, children, room),
            VISUAL_CHILDREN => give_children(object.downcast_ref::<Visual>().and_then(Visual::visual_children_snapshot), from, children, room),
            PANEL_CHILDREN => give_children(object.downcast_ref::<Panel>().map(|panel| panel.children().snapshot()), from, children, room),
            COLUMNS | ROWS | INLINES | TABLE_COLUMNS | SHOWN_COMMANDS | OVERFLOW_COMMANDS | OWN_ITEMS => {
                let which = match which {
                    INLINES => KNOWN_INLINES,
                    OWN_ITEMS => KNOWN_ITEMS,
                    _ => which,
                };
                let mut count = 0;
                crate::class_parts::with_list(object, which, &mut |list| count = list.give(from, children, room));
                count
            }
            _ => give_children(crate::managed_lists::elements_of(object, which), from, children, room),
        }
    }
}

/// Has .NET hear of each change of a list, by its number, for as long as both are there: by its place where the list `has_places` that are those of .NET.
fn watch<I: Clone + 'static>(object: &FerroObject, list: &FerroList<I>, which: i32, has_places: impl Fn(&FerroList<I>) -> bool + 'static) {
    let (weak, followed, seen) = (object.to_ref().downgrade(), list.downgrade_sender(), Cell::new(list.changes()));
    list.add_collection_changed(Rc::new(move |e: &NotifyCollectionChangedEventArgs<'_, I>| {
        let (Some(object), Some(list)) = (weak.upgrade(), FerroList::upgrade_sender(&followed)) else { return };
        let Some((data, calls)) = managed_of(&object) else { return };
        let is_next = list.changes() == seen.get().wrapping_add(1);
        seen.set(list.changes());
        let is_next = is_next && has_places(&list);
        let (at, removed, added) = match e.action {
            NotifyCollectionChangedAction::Add if is_next => (e.new_starting_index, 0, e.new_items.len()),
            NotifyCollectionChangedAction::Remove if is_next => (e.old_starting_index, e.old_items.len(), 0),
            NotifyCollectionChangedAction::Replace if is_next => (e.new_starting_index, e.old_items.len(), e.new_items.len()),
            // The whole list again.
            _ => (-1, 0, 0),
        };
        // SAFETY: .NET gave the function and the data for this object.
        unsafe { (calls.children_changed)(data, which, at, removed as i32, added as i32) };
    }));
}

/// Has FerroUI tell .NET the changes of a list of the children of an element (`children_changed`), which has the list as it is now. A
/// change is told by its place where it is the only one since the last that was told. Where a handler that heard of it first changed the
/// list again, .NET hears of that one before: both times it is told to read the whole list. Once for a list; UI thread only.
///
/// # Safety
/// `object` is the address of an object.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_tree_watch(object: *const FerroObject, which: i32) -> FerroStatus {
    // SAFETY: the caller's.
    let object = unsafe { &*object };
    status_of(|| match which {
        LOGICAL_CHILDREN => object.downcast_ref::<StyledElement>().into_iter().for_each(|element| watch(object, element.logical_children(), which, |_| true)),
        VISUAL_CHILDREN => object.downcast_ref::<Visual>().into_iter().for_each(|visual| watch(object, visual.visual_children(), which, |_| true)),
        INLINES | OWN_ITEMS => crate::class_parts::with_list(object, which, &mut |list| list.watch(object, which)),
        _ => object.downcast_ref::<Panel>().into_iter().for_each(|panel| watch(object, &panel.children(), which, |_| true)),
    })
}

/// A root of .NET that FerroUI shows somewhere leaves that when .NET puts it into a tree of its own.
fn leave_host(child: &FerroObject) {
    if !is_root(child) {
        return;
    }
    let Some(visual) = child.downcast_ref::<Visual>() else { return };
    let Some(host) = visual.visual_parent().filter(|host| data_or_unknown((**host).upcast()) == UNKNOWN) else { return };
    match (host.downcast_ref::<Panel>(), child.to_ref().cast::<Control>()) {
        (Some(panel), Some(child)) => panel.children().remove(&child),
        _ => host.visual_children().remove(&visual.to_ref()),
    };
}

/// Changes a list of the children of an element as .NET changed its own: at `at` the `gone` go, and then the `came` come. Where the list
/// has others at that place, those that go are looked for. A visual child leaves where it was. One that is no child of such a list, or is
/// the element itself or above it, is an error before anything changes. At `i32::MAX` a logical child that is one already stays where it is. The commands of a command bar (6, and 7 the secondary ones) are
/// those that come, whatever was there. The pages of a page with several (14) are those that come where `at` is -1; at -2 it has another list with them,
/// and at -3 none. UI thread only.
///
/// # Safety
/// `object` is the address of an object, `gone` and `came` have `gone_count` and `came_count` of them.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_tree_change(object: *const FerroObject, which: i32, at: i32, gone: *const *const c_void, gone_count: i32, came: *const *const c_void, came_count: i32) -> FerroStatus {
    fn all<'a>(first: *const *const c_void, count: i32) -> &'a [*const FerroObject] {
        // SAFETY: the caller's.
        if count == 0 { &[] } else { unsafe { std::slice::from_raw_parts(first.cast(), count as usize) } }
    }
    crate::changes::take_first!();
    // SAFETY: the caller's.
    let object = unsafe { (*object).to_ref() };
    let (gone, came) = (all(gone, gone_count), all(came, came_count));
    let changed = match which {
        // One that is added without a place is there once.
        // SAFETY: the caller's.
        LOGICAL_CHILDREN if at == i32::MAX && came.iter().all(|child| above_in_net(unsafe { &**child }, PARENT).is_some_and(|parent| std::ptr::eq(&*parent, &*object))) => Ok(FERRO_OK),
        LOGICAL_CHILDREN => object.downcast_ref::<StyledElement>().ok_or(FERRO_TYPE_MISMATCH).and_then(|element| change_of(&object, element.logical_children(), at, gone, came)),
        VISUAL_CHILDREN => object.downcast_ref::<Visual>().ok_or(FERRO_TYPE_MISMATCH).and_then(|visual| {
            let coming = coming::<Visual>(&object, came)?;
            Ok(status_of(|| {
                for child in &coming {
                    if let Some(before) = child.visual_parent() {
                        before.visual_children().remove(child);
                    }
                }
                change(visual.visual_children(), at, gone, coming, place_of, |_| {})
            }))
        }),
        COLUMNS | ROWS | INLINES | TABLE_COLUMNS | GIVEN_PAGES | OWN_ITEMS | PRIMARY_COMMANDS | SECONDARY_COMMANDS => {
            let mut changed = Err(FERRO_TYPE_MISMATCH);
            crate::class_parts::with_list(&object, which, &mut |list| changed = list.change(&object, at, gone, came));
            changed
        }
        _ => object.downcast_ref::<Panel>().ok_or(FERRO_TYPE_MISMATCH).and_then(|panel| {
            let coming = coming::<Control>(&object, came)?;
            // Before the list changes: a panel takes each child into three lists, and would have a refused one in the first of them.
            let refuse = |child: &Ref<Control>| {
                if let Some(parent) = child.visual_parent() {
                    ferroui_base::refuse!(State, (), "The control {child:?} already has a visual parent {parent:?} while trying to add it as a child of {object:?}.");
                }
            };
            Ok(status_of(|| change(&panel.children(), at, gone, coming, place_of, refuse)))
        }),
    };
    changed.unwrap_or_else(|status| status)
}

/// Whether an object is `above`, or in the tree below it.
fn is_in(object: &FerroObject, above: &FerroObject) -> bool {
    let mut at = object.to_ref().cast::<Visual>();
    while let Some(visual) = at {
        if std::ptr::eq::<FerroObject>((*visual).upcast(), above) {
            return true;
        }
        at = visual.visual_parent();
    }
    false
}

/// Moves `count` children of a list of an element. UI thread only.
///
/// # Safety
/// `object` is the address of an object.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_tree_move(object: *const FerroObject, which: i32, from: i32, count: i32, to: i32) -> FerroStatus {
    crate::changes::take_first!();
    // SAFETY: the caller's.
    let object = unsafe { &*object }.to_ref();
    let (from, count, to) = (from as usize, count as usize, to as usize);
    status_of(|| match which {
        LOGICAL_CHILDREN => object.downcast_ref::<StyledElement>().into_iter().for_each(|element| element.logical_children().move_range(from, count, to)),
        VISUAL_CHILDREN => object.downcast_ref::<Visual>().into_iter().for_each(|visual| visual.visual_children().move_range(from, count, to)),
        COLUMNS | ROWS | INLINES | TABLE_COLUMNS | GIVEN_PAGES | OWN_ITEMS => crate::class_parts::with_list(&object, which, &mut |list| list.move_children(from, count, to)),
        _ => object.downcast_ref::<Panel>().into_iter().for_each(|panel| panel.children().move_range(from, count, to)),
    })
}

/// Gives an element the parent `what` says, 0 the logical one and 2 the control whose template it is of, or none with null. UI thread only.
///
/// # Safety
/// `object` is the address of an object, `parent` too or null.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_tree_parent(object: *const FerroObject, what: i32, parent: *const FerroObject) -> FerroStatus {
    crate::changes::take_first!();
    // SAFETY: the caller's.
    let (object, parent) = unsafe { ((*object).to_ref(), parent.as_ref().map(FerroObject::to_ref)) };
    let Some(element) = object.downcast_ref::<StyledElement>() else { return FERRO_TYPE_MISMATCH };
    if what == TEMPLATED_PARENT {
        return status_of(|| element.set_templated_parent(parent));
    }
    let given = parent.is_some();
    let parent = parent.and_then(|parent| parent.cast::<StyledElement>());
    if given && parent.is_none() {
        return FERRO_TYPE_MISMATCH;
    }
    status_of(|| {
        leave_host(&object);
        element.set_parent(parent);
    })
}

/// Sets whether an element is drawn mirrored, by its flow direction and that of its parent. UI thread only.
///
/// # Safety
/// `object` is the address of an object.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_mirror(object: *const FerroObject) -> FerroStatus {
    // SAFETY: the caller's.
    let object = unsafe { &*object }.to_ref();
    status_of(|| object.downcast_ref::<Visual>().into_iter().for_each(Visual::invalidate_mirror_transform))
}

/// The number of the class the class with the number `class` derives from, 0 for none. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_base_type(class: i64) -> i64 {
    let _leaf = leaf();
    ferroui_capi::base_type_of(class)
}

/// Tells an element that it came into the logical tree of `root`, or left it, as a parent does whose child it is without being in its
/// list. UI thread only.
///
/// # Safety
/// `object` and `root` are the addresses of objects, `parent` too or null.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_tree_notify(object: *const FerroObject, is_attached: bool, root: *const FerroObject, parent: *const FerroObject) -> FerroStatus {
    crate::changes::take_first!();
    // SAFETY: the caller's.
    let (object, root, parent) = unsafe { ((*object).to_ref(), (*root).to_ref(), parent.as_ref().map(FerroObject::to_ref)) };
    let (Some(element), Some(root)) = (object.cast::<StyledElement>(), root.cast::<StyledElement>()) else { return FERRO_TYPE_MISMATCH };
    let e = LogicalTreeAttachmentEventArgs::new(root, element.clone(), parent.and_then(|parent| parent.cast::<StyledElement>()));
    status_of(|| if is_attached { element.notify_attached_to_logical_tree(&e) } else { element.notify_detached_from_logical_tree(&e) })
}

// ---- what happens ---------------------------------------------------------------------------------

type StyledTable = <StyledElement as ObjectType>::VTable;
type VisualTable = <Visual as ObjectType>::VTable;

fn address<T: ObjectType + Upcast<FerroObject>>(object: Option<&Ref<T>>) -> *const FerroObject {
    object.map_or(std::ptr::null(), |object| (**object).upcast())
}

/// Tells .NET what happened to an element, with the addresses of up to three others.
pub(crate) fn tell(this: &FerroObject, what: i32, others: [*const FerroObject; 3]) {
    if let Some((data, calls)) = managed_of(this) {
        // SAFETY: .NET gave the function and the data; the objects live through the call.
        unsafe { (calls.tree)(data, what, others[0].cast(), others[1].cast(), others[2].cast()) };
    }
}

fn attached_slot(this: &StyledElement, e: &LogicalTreeAttachmentEventArgs) {
    (original_table(this).on_attached_to_logical_tree)(this, e);
    tell(this.upcast(), ATTACHED, [address(Some(e.root())), address(e.parent()), address(Some(e.source()))]);
}

fn detached_slot(this: &StyledElement, e: &LogicalTreeAttachmentEventArgs) {
    (original_table(this).on_detached_from_logical_tree)(this, e);
    tell(this.upcast(), DETACHED, [address(Some(e.root())), address(e.parent()), address(Some(e.source()))]);
}

fn initialized_slot(this: &StyledElement) {
    (original_table(this).cold.on_initialized)(this);
    tell(this.upcast(), INITIALIZED, [std::ptr::null(); 3]);
}

/// An element that is in a tree again waits for no collector.
fn returns_slot(this: &Visual, e: &VisualTreeAttachmentEventArgs) {
    record_of(this.upcast()).into_iter().for_each(Record::unleave);
    (original_table(this).on_attached_to_visual_tree)(this, e);
}

fn leaves_slot(this: &Visual, e: &VisualTreeAttachmentEventArgs) {
    record_of(this.upcast()).into_iter().for_each(Record::leave);
    (original_table(this).on_detached_from_visual_tree)(this, e);
}

fn attached_visual_slot(this: &Visual, e: &VisualTreeAttachmentEventArgs) {
    returns_slot(this, e);
    tell(this.upcast(), ATTACHED_VISUAL, [address(visual_root(this).as_ref()), address(e.attachment_point()), std::ptr::null()]);
}

fn detached_visual_slot(this: &Visual, e: &VisualTreeAttachmentEventArgs) {
    leaves_slot(this, e);
    // One above it is its root still, where that is one of .NET.
    let root = visual_root(this).unwrap_or_else(|| top_of(e.root_visual().clone()));
    tell(this.upcast(), DETACHED_VISUAL, [address(Some(&root)), address(e.attachment_point()), std::ptr::null()]);
}

#[inline]
fn place_bit(property: &FerroProperty) -> u8 {
    if property == StyledElement::parent_property().as_property() {
        1
    } else if property == StyledElement::templated_parent_property().as_property() {
        2
    } else if property == Visual::visual_parent_property().as_property() {
        4
    } else if property == ContentPresenter::child_property().as_property() {
        8
    } else {
        0
    }
}

/// Whether `property` is a direct place property somebody in .NET listens to globally.
#[inline]
pub(crate) fn hears_global_place(property: &FerroProperty) -> bool {
    let global = GLOBAL_PLACES.load(Ordering::Relaxed);
    global != 0 && property.is_direct() && (place_bit(property) & global) != 0
}

/// Whether [`placed_slot`] or a global place listener has something to tell of a change of `property` on an object: what is not heard is not raised, and does not come there.
pub(crate) fn hears_place(object: &FerroObject, property: &FerroProperty) -> bool {
    if !property.is_direct() {
        return false;
    }
    let Some(record) = record_of(object) else {
        return false;
    };
    let hooks = record.hooks();
    let global = GLOBAL_PLACES.load(Ordering::Relaxed);
    if hooks & HOOK_PLACES == 0 && global == 0 {
        return false;
    }
    let bit = place_bit(property);
    bit != 0 && (hooks & HOOK_PLACES != 0 || (bit & global) != 0)
}

/// Tells .NET a change of a direct place property (`Parent`, `TemplatedParent`, `VisualParent`, `ContentPresenter.Child`).
pub(crate) fn tell_place(this: &FerroObject, change: &FerroPropertyChangedEventArgs<'_>) {
    let property = change.property();
    if !property.is_direct() {
        return;
    }
    fn parents<T: ObjectType + Upcast<FerroObject>>(change: &FerroPropertyChangedEventArgs<'_>) -> (*const FerroObject, *const FerroObject) {
        let old = change.old_value().and_then(|old| old.downcast_ref::<Option<Ref<T>>>());
        let new = change.new_value().downcast_ref::<Option<Ref<T>>>();
        (address(old.and_then(Option::as_ref)), address(new.and_then(Option::as_ref)))
    }
    let (what, (old, new)) = if property == StyledElement::parent_property().as_property() {
        (PARENT, parents::<StyledElement>(change))
    } else if property == StyledElement::templated_parent_property().as_property() {
        (TEMPLATED_PARENT, parents::<FerroObject>(change))
    } else if property == Visual::visual_parent_property().as_property() {
        (VISUAL_PARENT, parents::<Visual>(change))
    } else if property == ContentPresenter::child_property().as_property() {
        let (old, new) = parents::<Control>(change);
        return tell(this, CHILD, [old, new, std::ptr::null()]);
    } else {
        return;
    };
    // Who puts a root somewhere is above it only where that is .NET.
    let known = |parent: *const FerroObject| {
        // SAFETY: the parents live as long as the change is told.
        let is_known = unsafe { parent.as_ref() }.is_some_and(is_of_net);
        if is_known { parent } else { std::ptr::null() }
    };
    let (old, new) = if is_top(this) { (known(old), known(new)) } else { (old, new) };
    if old != new {
        tell(this, PLACED + what, [old, new, std::ptr::null()]);
    }
}

/// The slot of the changes for an object somebody hears about its place: its parents are properties, too.
pub(crate) fn placed_slot(this: &FerroObject, change: &FerroPropertyChangedEventArgs<'_>) {
    if class_of(this).is_some() {
        crate::store::changed_slot(this, change);
    } else {
        crate::store::made_slot(this, change);
    }
    if !hears_global_place(change.property()) {
        tell_place(this, change);
    }
}

/// The slots every element of a class of .NET has: they tell nobody, and write how many wait for the collector.
///
/// # Safety
/// `table` is a table of `object`.
pub(crate) unsafe fn patch_visual(table: *mut u8) {
    // SAFETY: the caller's.
    let visual = unsafe { &mut *(table as *mut VisualTable) };
    visual.on_attached_to_visual_tree = returns_slot;
    visual.on_detached_from_visual_tree = leaves_slot;
}

/// The slots of an element whose place somebody hears about.
///
/// # Safety
/// `table` is a table of `object`.
pub(crate) unsafe fn patch(table: *mut u8, object: &FerroObject) {
    if !object.is::<StyledElement>() {
        return;
    }
    // SAFETY: the caller's.
    let styled = unsafe { &mut *(table as *mut StyledTable) };
    styled.on_attached_to_logical_tree = attached_slot;
    styled.on_detached_from_logical_tree = detached_slot;
    let mut cold = *styled.cold;
    cold.on_initialized = initialized_slot;
    styled.cold = Box::leak(Box::new(cold));
    if object.is::<Visual>() {
        // SAFETY: the caller's.
        let visual = unsafe { &mut *(table as *mut VisualTable) };
        visual.on_attached_to_visual_tree = attached_visual_slot;
        visual.on_detached_from_visual_tree = detached_visual_slot;
    }
}

/// The slot that makes an element a root.
///
/// # Safety
/// `table` is a table of `object`.
pub(crate) unsafe fn patch_root(table: *mut u8, object: &FerroObject) {
    if object.is::<StyledElement>() {
        // SAFETY: the caller's.
        let styled = unsafe { &mut *(table as *mut StyledTable) };
        let mut cold = *styled.cold;
        cold.is_logical_root = |_| true;
        styled.cold = Box::leak(Box::new(cold));
    }
    if object.is::<Layoutable>() {
        // SAFETY: as above.
        let visual = unsafe { &mut *(table as *mut VisualTable) };
        let mut cold = *visual.cold;
        cold.on_attached_to_visual_tree_core = attached_root_slot;
        visual.cold = Box::leak(Box::new(cold));
    }
}

/// A root comes into a window: with a layout manager of its own it comes with a source that has this one, and so does what is below it.
fn attached_root_slot(this: &Visual, e: &VisualTreeAttachmentEventArgs) {
    let own = this.downcast_ref::<Layoutable>().and_then(|root| crate::members_layout::source_of(root, e.presentation_source()));
    // What shows it is not what shows its parent, by which that knows a child a handler has attached already.
    if own.is_some() && this.is_attached_to_visual_tree() {
        return;
    }
    let own = own.map(|source| VisualTreeAttachmentEventArgs::new(e.attachment_point().cloned(), source));
    (original_table(this).cold.on_attached_to_visual_tree_core)(this, own.as_ref().unwrap_or(e));
}

#[cfg(test)]
#[path = "managed_trees_tests.rs"]
// Those that show a window are called where the crate has one (`tests::on_the_ui_thread`).
#[cfg_attr(not(all(feature = "headless", feature = "skia")), allow(dead_code))]
pub(crate) mod tests;
