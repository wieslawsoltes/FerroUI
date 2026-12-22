//! The trees of the elements. There is one of each, that of FerroUI: .NET asks who is above an element and who is below it, and keeps a
//! list of the children only where somebody asked for one. What happens in a tree .NET hears where its class overrides the member for
//! that, or somebody listens (`HOOK_TREES`).

use crate::managed::{class_of, leaf, managed_of, original_table, status_of};
use crate::managed_calls::HOOK_ROOT;
use crate::records::{record_of, Record};
use ferroui_base::collections::{FerroList, NotifyCollectionChangedAction, NotifyCollectionChangedEventArgs};
use ferroui_base::interactivity::Interactive;
use ferroui_base::language_binding::Marks;
use ferroui_base::logical_tree::LogicalTreeAttachmentEventArgs;
use ferroui_base::utilities::WeakEventSender;
use ferroui_base::{FerroObject, FerroPropertyChangedEventArgs, ObjectType, Ref, StyledElement, TypeInfo, Upcast, Visual, VisualTreeAttachmentEventArgs};
use ferroui_capi::{handle_of, FerroHandle, FerroStatus, FERRO_INVALID_VALUE, FERRO_TYPE_MISMATCH};
use ferroui_controls::documents::{InlineCollection, Span};
use ferroui_controls::presenters::ContentPresenter;
use ferroui_controls::{Control, Grid, ItemsControl, Panel, TableView, TextBlock, TopLevel};
use std::cell::Cell;
use std::ffi::c_void;
use std::rc::Rc;

// What an element has above it (`FerroTree` in .NET, which `enums` in `bridge.json` writes from here to the last).
pub(crate) const PARENT: i32 = 0;
pub(crate) const VISUAL_PARENT: i32 = 1;
pub(crate) const TEMPLATED_PARENT: i32 = 2;
const INHERITANCE_PARENT: i32 = 3;
const LOGICAL_ROOT: i32 = 4;
const VISUAL_ROOT: i32 = 5;
const INTERACTIVE_PARENT: i32 = 6;
// What an items control shows its items with.
const ITEMS_PRESENTER: i32 = 7;
const ITEMS_PANEL: i32 = 8;

// The lists of what is below it (`FerroBelow` in .NET, to the last below).
const LOGICAL_CHILDREN: i32 = 0;
pub(crate) const VISUAL_CHILDREN: i32 = 1;
const PANEL_CHILDREN: i32 = 2;
const COLUMNS: i32 = 3;
const ROWS: i32 = 4;
const INLINES: i32 = 5;
// Lists of a control that are not all of its children (`managed_lists.rs`).
pub(crate) const PRIMARY_COMMANDS: i32 = 6;
const SECONDARY_COMMANDS: i32 = 7;
pub(crate) const SHOWN_COMMANDS: i32 = 8;
pub(crate) const OVERFLOW_COMMANDS: i32 = 9;
pub(crate) const OPENED_POPUPS: i32 = 10;
pub(crate) const PAGES: i32 = 11;
pub(crate) const MODAL_PAGES: i32 = 12;
const TABLE_COLUMNS: i32 = 13;

// What happens to it (`tree` in `bridge.json`).
const ATTACHED: i32 = 0;
const DETACHED: i32 = 1;
const ATTACHED_VISUAL: i32 = 2;
const DETACHED_VISUAL: i32 = 3;
const INITIALIZED: i32 = 4;
const PLACED: i32 = 5;
const CHILD: i32 = 8;

/// There is an element, and .NET has no object for it.
const UNKNOWN: isize = 1;

ferroui_base::ferro_thread_local! {
    /// Whether an element that is no window is a root of its own.
    static HAS_ROOTS: Cell<bool> = const { Cell::new(false) };
}

/// Where .NET reads how many elements wait for its collector, and behind it how many may until it asks for a collection: it writes the largest
/// number there once it did.
#[no_mangle]
pub extern "C" fn ferro_avalonia_left() -> *mut i32 {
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
    HAS_ROOTS.with(|roots| roots.set(true));
    if let Some(element) = object.downcast_ref::<StyledElement>() {
        element.become_logical_root();
    }
}

/// The root of the visual tree of an element: one of .NET in a window of FerroUI is the root of what is in it.
pub(crate) fn visual_root(visual: &Visual) -> Option<Ref<Visual>> {
    if HAS_ROOTS.with(Cell::get) {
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

fn above(object: &FerroObject, what: i32) -> Option<Ref<FerroObject>> {
    if what == INHERITANCE_PARENT {
        return object.inheritance_parent();
    }
    let element = object.downcast_ref::<StyledElement>()?;
    match what {
        PARENT => element.parent().map(Ref::upcast),
        TEMPLATED_PARENT => element.templated_parent(),
        LOGICAL_ROOT => element.attached_logical_root().map(Ref::upcast),
        VISUAL_PARENT => object.downcast_ref::<Visual>()?.visual_parent().map(Ref::upcast),
        VISUAL_ROOT => visual_root(object.downcast_ref::<Visual>()?).map(Ref::upcast),
        INTERACTIVE_PARENT => object.downcast_ref::<Interactive>()?.interactive_parent().map(Ref::upcast),
        ITEMS_PRESENTER => object.downcast_ref::<ItemsControl>()?.presenter().map(Ref::upcast),
        ITEMS_PANEL => object.downcast_ref::<ItemsControl>()?.items_panel_root().map(Ref::upcast),
        _ => None,
    }
}

/// [`above`] as .NET has it: of a root of .NET nothing is above but what .NET put it into.
pub(crate) fn above_in_net(object: &FerroObject, what: i32) -> Option<Ref<FerroObject>> {
    let found = above(object, what)?;
    let is_hidden = matches!(what, PARENT | VISUAL_PARENT | INTERACTIVE_PARENT) && is_top(object) && !is_of_net(&found);
    (!is_hidden).then_some(found)
}

/// The .NET object of an object, `UNKNOWN` without one.
fn data_or_unknown(object: &FerroObject) -> isize {
    record_of(object).map(|record| record.data.get() as isize).filter(|data| *data != 0).unwrap_or(UNKNOWN)
}

/// The .NET object of what an element has above it: 0 where there is nothing, 1 where .NET has no object for it. Of a root of .NET
/// nothing is above but what .NET put it into. It reads, and calls nobody; UI thread only.
///
/// # Safety
/// `object` is the address of an object.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_above(object: *const FerroObject, what: i32) -> isize {
    let _leaf = leaf();
    // SAFETY: the caller's.
    above_in_net(unsafe { &*object }, what).map_or(0, |found| data_or_unknown(&found))
}

/// The handle of what an element has above it, with one more reference. 0 for none; UI thread only.
///
/// # Safety
/// `object` is the address of an object.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_above_handle(object: *const FerroObject, what: i32) -> FerroHandle {
    // SAFETY: the caller's.
    above(unsafe { &*object }, what).and_then(handle_of).unwrap_or_default()
}

/// The .NET object of the element .NET made that is the nearest around one FerroUI made: that one keeps what .NET has for the other. 0 for
/// none. It reads, and calls nobody; UI thread only.
///
/// # Safety
/// `object` is the address of an object.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_owner_of(object: *const FerroObject) -> isize {
    let _leaf = leaf();
    // SAFETY: the caller's.
    let mut at = unsafe { &*object }.to_ref();
    loop {
        let Some(element) = at.downcast_ref::<StyledElement>() else { return 0 };
        // The host of a window is around it, and its logical parent is the window.
        let around = element.templated_parent().or_else(|| at.downcast_ref::<Visual>().filter(|_| !at.is::<TopLevel>()).and_then(|visual| visual.visual_parent().map(Ref::upcast)));
        let Some(next) = around.or_else(|| element.parent().map(Ref::upcast)) else { return 0 };
        if is_of_net(&next) {
            return data_or_unknown(&next);
        }
        at = next;
    }
}

/// The .NET object of the object at an address, 1 without one; 0 for none. It reads, and calls nobody.
///
/// # Safety
/// `object` is the address of an object, or null.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_data_at(object: *const FerroObject) -> isize {
    let _leaf = leaf();
    // SAFETY: the caller's.
    unsafe { object.as_ref() }.map_or(0, data_or_unknown)
}

/// The handle of the object at an address, with one more reference. UI thread only.
///
/// # Safety
/// `object` is the address of an object.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_handle_at(object: *const FerroObject) -> FerroHandle {
    // SAFETY: the caller's.
    handle_of(unsafe { &*object }.to_ref()).unwrap_or_default()
}

/// Whether an element is in a logical tree (1), in a visual tree (2), is initialized (4), and is drawn mirrored (8). It reads, and calls
/// nobody; UI thread only.
///
/// # Safety
/// `object` is the address of an object.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_tree_state(object: *const FerroObject) -> i32 {
    let _leaf = leaf();
    // SAFETY: the caller's.
    let object = unsafe { &*object };
    let Some(element) = object.downcast_ref::<StyledElement>() else { return 0 };
    let visual = object.downcast_ref::<Visual>();
    i32::from(element.is_attached_to_logical_tree())
        | i32::from(visual.is_some_and(Visual::is_attached_to_visual_tree)) << 1
        | i32::from(element.is_initialized()) << 2
        | i32::from(visual.is_some_and(Visual::has_mirror_transform)) << 3
}

/// A child for .NET: its object as [`ferro_avalonia_data_at`] gives it, and where it is.
#[repr(C)]
pub struct TreeChild {
    pub data: isize,
    pub place: *const c_void,
}

/// The inlines of a text block or of a span, of which .NET knows from now on: a new text takes them away at once.
fn inlines_of(object: &FerroObject) -> Option<InlineCollection> {
    if let Some(record) = record_of(object).filter(|_| object.is::<TextBlock>()) {
        crate::changes::take();
        record.add_watch(Marks::of(TextBlock::text_property().id()));
    }
    match object.downcast_ref::<TextBlock>() {
        Some(block) => block.inlines(),
        None => object.downcast_ref::<Span>().map(Span::inlines),
    }
}

/// Writes `room` children of an element from `from` on, of the list `which` (0 logical, 1 visual, 2 those of a panel, 3 the columns and 4
/// the rows of a grid, 5 the inlines of a text block or of a span, 8 the commands a command bar shows and 9 those in its overflow, 10 the
/// popups that are open in a window, 11 the pages of a navigation page and 12 those over all, 13 the columns of a table view), and returns how many
/// the list has. It reads, and calls nobody; UI thread only.
///
/// # Safety
/// `object` is the address of an object; `children` has room for `room`.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_tree_children(object: *const FerroObject, which: i32, from: i32, children: *mut TreeChild, room: i32) -> i32 {
    let _leaf = leaf();
    // SAFETY: the caller's.
    let object = unsafe { &*object };
    let (from, room) = (from as usize, room as usize);
    fn give<T: ObjectType + Upcast<FerroObject>>(all: Option<Rc<Vec<Ref<T>>>>, from: usize, children: *mut TreeChild, room: usize) -> i32 {
        let Some(all) = all else { return 0 };
        for (at, child) in all.iter().skip(from).take(room).enumerate() {
            let child: &FerroObject = (**child).upcast();
            // SAFETY: the caller's.
            unsafe { children.add(at).write(TreeChild { data: data_or_unknown(child), place: std::ptr::from_ref(child).cast() }) };
        }
        all.len() as i32
    }
    match which {
        LOGICAL_CHILDREN => give(object.downcast_ref::<StyledElement>().and_then(StyledElement::logical_children_snapshot), from, children, room),
        VISUAL_CHILDREN => give(object.downcast_ref::<Visual>().and_then(Visual::visual_children_snapshot), from, children, room),
        PANEL_CHILDREN => give(object.downcast_ref::<Panel>().map(|panel| panel.children().snapshot()), from, children, room),
        COLUMNS => give(object.downcast_ref::<Grid>().map(|grid| grid.column_definitions().snapshot()), from, children, room),
        ROWS => give(object.downcast_ref::<Grid>().map(|grid| grid.row_definitions().snapshot()), from, children, room),
        INLINES => give(inlines_of(object).map(|inlines| inlines.snapshot()), from, children, room),
        TABLE_COLUMNS => give(object.downcast_ref::<TableView>().map(|table| table.columns().snapshot()), from, children, room),
        _ => give(crate::managed_lists::elements_of(object, which), from, children, room),
    }
}

// The ways through the trees (`FerroWalk` in .NET).
const WALK_LOGICAL_ANCESTORS: i32 = 0;
const WALK_VISUAL_ANCESTORS: i32 = 1;
#[cfg(test)]
const WALK_LOGICAL_DESCENDANTS: i32 = 2;
const WALK_VISUAL_DESCENDANTS: i32 = 3;

/// The child of an element at a place, of one of the two trees.
fn child_at(object: &FerroObject, is_visual: bool, at: usize) -> Option<Ref<FerroObject>> {
    if is_visual {
        object.downcast_ref::<Visual>()?.visual_children_snapshot()?.get(at).cloned().map(Ref::upcast)
    } else {
        object.downcast_ref::<StyledElement>()?.logical_children_snapshot()?.get(at).cloned().map(Ref::upcast)
    }
}

/// The place an element has among the children of another, of one of the two trees.
fn place_in(parent: &FerroObject, child: &FerroObject, is_visual: bool) -> Option<usize> {
    fn find<T: ObjectType + Upcast<FerroObject>>(all: &[Ref<T>], child: &FerroObject) -> Option<usize> {
        all.iter().position(|one| std::ptr::eq::<FerroObject>((**one).upcast(), child))
    }
    if is_visual {
        find(&*parent.downcast_ref::<Visual>()?.visual_children_snapshot()?, child)
    } else {
        find(&*parent.downcast_ref::<StyledElement>()?.logical_children_snapshot()?, child)
    }
}

/// What is above an element in one of the two trees for .NET: nothing above a root of it.
fn parent_in(object: &FerroObject, is_visual: bool) -> Option<Ref<FerroObject>> {
    above(object, if is_visual { VISUAL_PARENT } else { PARENT }).filter(|found| !is_top(object) || is_of_net(found))
}

/// The elements from one down to another that is below it, each with the place of the child that comes next; none where the other is below it
/// no more.
fn way_to(from: &FerroObject, to: &FerroObject, is_visual: bool) -> Option<Vec<(Ref<FerroObject>, usize)>> {
    let mut way = vec![(to.to_ref(), 0)];
    while let Some((at, _)) = way.last().filter(|(at, _)| !std::ptr::eq::<FerroObject>(&**at, from)) {
        let parent = above(at, if is_visual { VISUAL_PARENT } else { PARENT })?;
        let place = place_in(&parent, at, is_visual)?;
        way.push((parent, place + 1));
    }
    way.reverse();
    Some(way)
}

/// Writes up to `room` elements on a way through a tree from an element on, which is none of them, and returns how many there were: with
/// `how` 0 those above it in the logical tree, with 1 those above it in the visual tree, with 2 and 3 those below it in these trees, each
/// before what is below it. With `after`, one of the elements of the way, it goes on after that. With `class` it gives only the elements of
/// that class. It reads, and calls nobody; UI thread only.
///
/// # Safety
/// `from` is the address of an object, `after` too or null; `class` is a type this library gave, or null; `found` has room for `room`.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_tree_walk(from: *const FerroObject, after: *const FerroObject, how: i32, class: *const TypeInfo, found: *mut TreeChild, room: i32) -> i32 {
    let _leaf = leaf();
    // SAFETY: the caller's; a type lives as long as the process.
    let (from, after, class) = unsafe { (&*from, after.as_ref(), class.as_ref()) };
    let is_visual = matches!(how, WALK_VISUAL_ANCESTORS | WALK_VISUAL_DESCENDANTS);
    let mut count = 0;
    // False when there is no room for another.
    let mut give = |object: &FerroObject| {
        if class.is_none_or(|class| class.is_assignable_from(object.get_type())) {
            // SAFETY: the caller's.
            unsafe { found.add(count as usize).write(TreeChild { data: data_or_unknown(object), place: std::ptr::from_ref(object).cast() }) };
            count += 1;
        }
        count < room
    };
    if room <= 0 {
        return 0;
    }
    if matches!(how, WALK_LOGICAL_ANCESTORS | WALK_VISUAL_ANCESTORS) {
        let mut at = after.unwrap_or(from).to_ref();
        while let Some(next) = parent_in(&at, is_visual) {
            if !give(&next) {
                break;
            }
            at = next;
        }
        return count;
    }
    let Some(mut way) = after.map_or_else(|| Some(vec![(from.to_ref(), 0)]), |after| way_to(from, after, is_visual)) else { return 0 };
    while let Some((at, next)) = way.last_mut() {
        let Some(child) = child_at(at, is_visual, *next) else {
            way.pop();
            continue;
        };
        *next += 1;
        if !give(&child) {
            break;
        }
        way.push((child, 0));
    }
    count
}

/// Has FerroUI tell .NET the changes of a list of the children of an element (`children_changed`), which has the list as it is now. A
/// change is told by its place where it is the only one since the last that was told. Where a handler that heard of it first changed the
/// list again, .NET hears of that one before: both times it is told to read the whole list. Once for a list; UI thread only.
///
/// # Safety
/// `object` is the address of an object.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_tree_watch(object: *const FerroObject, which: i32) -> FerroStatus {
    // SAFETY: the caller's.
    let object = unsafe { &*object };
    fn watch<T: ObjectType>(object: &FerroObject, list: &FerroList<Ref<T>>, which: i32) {
        let (weak, followed, seen) = (object.to_ref().downgrade(), list.downgrade_sender(), Cell::new(list.changes()));
        list.add_collection_changed(Rc::new(move |e: &NotifyCollectionChangedEventArgs<'_, Ref<T>>| {
            let (Some(object), Some(list)) = (weak.upgrade(), FerroList::upgrade_sender(&followed)) else { return };
            let Some((data, calls)) = managed_of(&object) else { return };
            let is_next = list.changes() == seen.get().wrapping_add(1);
            seen.set(list.changes());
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
    status_of(|| match which {
        LOGICAL_CHILDREN => object.downcast_ref::<StyledElement>().into_iter().for_each(|element| watch(object, element.logical_children(), which)),
        VISUAL_CHILDREN => object.downcast_ref::<Visual>().into_iter().for_each(|visual| watch(object, visual.visual_children(), which)),
        INLINES => inlines_of(object).into_iter().for_each(|inlines| watch(object, &inlines, which)),
        _ => object.downcast_ref::<Panel>().into_iter().for_each(|panel| watch::<Control>(object, &panel.children(), which)),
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
/// those that come, whatever was there. UI thread only.
///
/// # Safety
/// `object` is the address of an object, `gone` and `came` have `gone_count` and `came_count` of them.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_tree_change(object: *const FerroObject, which: i32, at: i32, gone: *const *const c_void, gone_count: i32, came: *const *const c_void, came_count: i32) -> FerroStatus {
    fn all<'a>(first: *const *const c_void, count: i32) -> &'a [*const FerroObject] {
        // SAFETY: the caller's.
        if count == 0 { &[] } else { unsafe { std::slice::from_raw_parts(first.cast(), count as usize) } }
    }
    /// Those that come, of the class of the list.
    fn coming<T: ObjectType>(object: &FerroObject, came: &[*const FerroObject]) -> Result<Vec<Ref<T>>, FerroStatus> {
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
    fn change<T: ObjectType + Upcast<FerroObject>>(list: &FerroList<Ref<T>>, at: i32, gone: &[*const FerroObject], mut coming: Vec<Ref<T>>, refuse: impl Fn(&Ref<T>)) {
        let place = |child: &Ref<T>| std::ptr::from_ref::<FerroObject>((**child).upcast());
        let at = usize::try_from(at).unwrap_or(usize::MAX);
        if !gone.is_empty() {
            let known = list.snapshot();
            let is_there = known.get(at..at.saturating_add(gone.len())).is_some_and(|there| there.iter().map(place).eq(gone.iter().copied()));
            drop(known);
            if is_there {
                list.remove_range(at, gone.len());
            } else {
                for child in gone {
                    let found = list.snapshot().iter().position(|there| std::ptr::eq(place(there), *child));
                    found.into_iter().for_each(|at| list.remove_at(at));
                }
            }
        }
        for child in &coming {
            leave_host((**child).upcast());
            refuse(child);
        }
        if coming.len() == 1 {
            list.insert(at.min(list.count()), coming.remove(0));
        } else if !coming.is_empty() {
            list.insert_range(at.min(list.count()), coming);
        }
    }
    fn change_of<T: ObjectType + Upcast<FerroObject>>(object: &FerroObject, list: &FerroList<Ref<T>>, at: i32, gone: &[*const FerroObject], came: &[*const FerroObject]) -> Result<FerroStatus, FerroStatus> {
        let coming = coming(object, came)?;
        Ok(status_of(|| change(list, at, gone, coming, |_| {})))
    }
    // SAFETY: the caller's.
    let object = unsafe { (*object).to_ref() };
    let (gone, came) = (all(gone, gone_count), all(came, came_count));
    let changed = match which {
        // One that is added without a place is there once.
        // SAFETY: the caller's.
        LOGICAL_CHILDREN if at == i32::MAX && came.iter().all(|child| parent_in(unsafe { &**child }, false).is_some_and(|parent| parent == object)) => Ok(FERRO_OK),
        LOGICAL_CHILDREN => object.downcast_ref::<StyledElement>().ok_or(FERRO_TYPE_MISMATCH).and_then(|element| change_of(&object, element.logical_children(), at, gone, came)),
        VISUAL_CHILDREN => object.downcast_ref::<Visual>().ok_or(FERRO_TYPE_MISMATCH).and_then(|visual| {
            let coming = coming::<Visual>(&object, came)?;
            Ok(status_of(|| {
                for child in &coming {
                    if let Some(before) = child.visual_parent() {
                        before.visual_children().remove(child);
                    }
                }
                change(visual.visual_children(), at, gone, coming, |_| {})
            }))
        }),
        COLUMNS => object.downcast_ref::<Grid>().ok_or(FERRO_TYPE_MISMATCH).and_then(|grid| change_of(&object, &grid.column_definitions(), at, gone, came)),
        ROWS => object.downcast_ref::<Grid>().ok_or(FERRO_TYPE_MISMATCH).and_then(|grid| change_of(&object, &grid.row_definitions(), at, gone, came)),
        INLINES => inlines_of(&object).ok_or(FERRO_TYPE_MISMATCH).and_then(|inlines| change_of(&object, &inlines, at, gone, came)),
        TABLE_COLUMNS => object.downcast_ref::<TableView>().ok_or(FERRO_TYPE_MISMATCH).and_then(|table| change_of(&object, &table.columns(), at, gone, came)),
        // SAFETY: the caller's.
        PRIMARY_COMMANDS | SECONDARY_COMMANDS => unsafe { crate::managed_lists::give_commands(&object, which, came) },
        _ => object.downcast_ref::<Panel>().ok_or(FERRO_TYPE_MISMATCH).and_then(|panel| {
            let coming = coming::<Control>(&object, came)?;
            // Before the list changes: a panel takes each child into three lists, and would have a refused one in the first of them.
            let refuse = |child: &Ref<Control>| {
                if let Some(parent) = child.visual_parent() {
                    panic!("The control {child:?} already has a visual parent {parent:?} while trying to add it as a child of {object:?}.");
                }
            };
            Ok(status_of(|| change(&panel.children(), at, gone, coming, refuse)))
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
pub unsafe extern "C" fn ferro_avalonia_tree_move(object: *const FerroObject, which: i32, from: i32, count: i32, to: i32) -> FerroStatus {
    // SAFETY: the caller's.
    let object = unsafe { &*object }.to_ref();
    let (from, count, to) = (from as usize, count as usize, to as usize);
    status_of(|| match which {
        LOGICAL_CHILDREN => object.downcast_ref::<StyledElement>().into_iter().for_each(|element| element.logical_children().move_range(from, count, to)),
        VISUAL_CHILDREN => object.downcast_ref::<Visual>().into_iter().for_each(|visual| visual.visual_children().move_range(from, count, to)),
        COLUMNS => object.downcast_ref::<Grid>().into_iter().for_each(|grid| grid.column_definitions().move_range(from, count, to)),
        ROWS => object.downcast_ref::<Grid>().into_iter().for_each(|grid| grid.row_definitions().move_range(from, count, to)),
        INLINES => inlines_of(&object).into_iter().for_each(|inlines| inlines.move_range(from, count, to)),
        TABLE_COLUMNS => object.downcast_ref::<TableView>().into_iter().for_each(|table| table.columns().move_range(from, count, to)),
        _ => object.downcast_ref::<Panel>().into_iter().for_each(|panel| panel.children().move_range(from, count, to)),
    })
}

/// Gives an element the parent `what` says, 0 the logical one and 2 the control whose template it is of, or none with null. UI thread only.
///
/// # Safety
/// `object` is the address of an object, `parent` too or null.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_tree_parent(object: *const FerroObject, what: i32, parent: *const FerroObject) -> FerroStatus {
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
pub unsafe extern "C" fn ferro_avalonia_mirror(object: *const FerroObject) -> FerroStatus {
    // SAFETY: the caller's.
    let object = unsafe { &*object }.to_ref();
    status_of(|| object.downcast_ref::<Visual>().into_iter().for_each(Visual::invalidate_mirror_transform))
}

/// The number of the class the class with the number `class` derives from, 0 for none. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_base_type(class: i64) -> i64 {
    let _leaf = leaf();
    ferroui_capi::base_type_of(class)
}

/// Tells an element that it came into the logical tree of `root`, or left it, as a parent does whose child it is without being in its
/// list. UI thread only.
///
/// # Safety
/// `object` and `root` are the addresses of objects, `parent` too or null.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_tree_notify(object: *const FerroObject, is_attached: bool, root: *const FerroObject, parent: *const FerroObject) -> FerroStatus {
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
fn tell(this: &FerroObject, what: i32, others: [*const FerroObject; 3]) {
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
    (original_table(this).on_initialized)(this);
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

/// The slot of the changes for an object somebody hears about its place: its parents are properties, too.
pub(crate) fn placed_slot(this: &FerroObject, change: &FerroPropertyChangedEventArgs<'_>) {
    if class_of(this).is_some() {
        crate::store::changed_slot(this, change);
    } else {
        (original_table(this).on_property_changed_core)(this, change);
    }
    fn parents<T: ObjectType + Upcast<FerroObject>>(change: &FerroPropertyChangedEventArgs<'_>) -> (*const FerroObject, *const FerroObject) {
        let old = change.old_value().and_then(|old| old.downcast_ref::<Option<Ref<T>>>());
        let new = change.new_value().downcast_ref::<Option<Ref<T>>>();
        (address(old.and_then(Option::as_ref)), address(new.and_then(Option::as_ref)))
    }
    let property = change.property();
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
    styled.on_initialized = initialized_slot;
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
        unsafe { (*(table as *mut StyledTable)).is_logical_root = |_| true };
    }
}

#[cfg(test)]
#[path = "managed_trees_tests.rs"]
pub(crate) mod tests;
