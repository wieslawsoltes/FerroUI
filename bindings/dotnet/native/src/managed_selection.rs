//! A selection of .NET is one of FerroUI: .NET reads it where it is, by functions that call nothing, changes it with one call each, and is told
//! a change in one call, by the ranges of the indexes that joined it and left it: not where it selects one item of a control and nobody in .NET
//! hears of it ([`ferro_dotnet_select`]). What an item is, .NET knows by its index; one that leaves the items with the same change is named by
//! its place among those that leave.
//!
//! The model is that of a control, or of an object of its own, which an application makes without a control ([`ManagedSelection`]): .NET counts its
//! items with each change and says what becomes of them. A control that is given one asks that object. A model of a class an application writes
//! itself is one of .NET, which the control asks by the same numbers ([`ManagedModel`]).

use crate::managed::{address_of, callbacks, item_that_is, items_of, leaf, marked_items, original_table, owner_of, peer_data, status_of, wanted_items, wanted_places, ItemsChange, ManagedItem};
use crate::managed_calls::{HOOK_SELECTING, HOOK_TREES};
use crate::managed_content::{bound, copied, ItemBinding};
use crate::managed_object::{Form, ManagedObject};
use crate::managed_trees::{tell as tell_element, UPDATED};
use crate::records::{record_of, Record};
use ferroui_base::collections::NotifyCollectionChangedAction;
use ferroui_base::data::model::{Event, INotifyPropertyChanged};
use ferroui_base::reactive::IDisposable;
use ferroui_base::utilities::HandlerList;
use ferroui_base::{BoxedValue, FerroObject, FerroObjectImpl, FerroProperty, ObjectType, Ref, StyledElement, Upcast, WeakRef};
use ferroui_capi::{handle_of, object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT};
use ferroui_controls::language_binding::{self as binding, Hooks, Selected, SelectionChange};
use ferroui_controls::primitives::SelectingItemsControl;
use ferroui_controls::selection::{
    CollectionChangeState, ISelectionModel, IReadOnlySelectionList, IndexRange, ReadOnlySelectionList, SelectionModel, SelectionModelImpl,
    SelectionModelIndexesChangedEventArgs, SelectionModelSelectionChangedEventArgs, SelectionModelSelectionChangedEventArgsOf,
};
use ferroui_controls::{IItemsList, ItemsChangedEventArgs, ItemsSource, ItemsView, SelectionMode, TreeView};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::ffi::c_void;
use std::rc::{Rc, Weak};

// What is read of a selection, and done to it (`FerroSelect` in .NET). A number with the name of a member of the models of .NET is that member.
/// The selected index, or -1.
const SELECTION_SELECTED_INDEX: i32 = 0;
/// The index a range starts from.
const SELECTION_ANCHOR_INDEX: i32 = 1;
/// How many are selected.
const SELECTION_COUNT: i32 = 2;
/// Whether only one can be.
const SELECTION_SINGLE_SELECT: i32 = 3;
/// Whether the one at an index is.
const SELECTION_IS_SELECTED: i32 = 4;
/// The index of the n-th that is.
const SELECTION_SELECTED_AT: i32 = 5;

// What is done to it. `ferro_dotnet_select` selects one item of a control.
const SELECTION_SET_SELECTED_INDEX: i32 = 6;
const SELECTION_SET_ANCHOR_INDEX: i32 = 7;
const SELECTION_SET_SINGLE_SELECT: i32 = 8;
const SELECTION_BEGIN_BATCH_UPDATE: i32 = 9;
const SELECTION_END_BATCH_UPDATE: i32 = 10;
const SELECTION_SELECT: i32 = 11;
const SELECTION_DESELECT: i32 = 12;
const SELECTION_SELECT_RANGE: i32 = 13;
const SELECTION_DESELECT_RANGE: i32 = 14;
const SELECTION_SELECT_ALL: i32 = 15;
const SELECTION_CLEAR: i32 = 16;

// What is done to the one of a control only.
/// Its items are those the control has now.
const SELECTION_TAKE_SOURCE: i32 = 17;
/// An update of the control begins, or all end.
const SELECTION_BEGIN_UPDATE: i32 = 18;
const SELECTION_END_UPDATE: i32 = 19;
/// Selects the first item where one is always selected.
const SELECTION_SELECT_FIRST: i32 = 20;

// Of both.
/// Holds back what changes while the items do, and commits it.
const SELECTION_ON_SOURCE_COLLECTION_CHANGE_STARTED: i32 = 21;
const SELECTION_ON_SOURCE_COLLECTION_CHANGE_FINISHED: i32 = 22;
/// .NET hears every property and the indexes that are others, or no longer.
const SELECTION_WATCH: i32 = 23;

// Of an object of its own.
/// It has a source, or none any more.
const SELECTION_SET_SOURCE: i32 = 24;
/// The class of .NET overrides the members with these marks (`OVERRIDES_*`).
const SELECTION_OVERRIDES: i32 = 25;
/// Whether it keeps ranges, which a model of one item does not.
const SELECTION_RANGES_ENABLED: i32 = 26;
const SELECTION_SET_RANGES_ENABLED: i32 = 27;
/// Adds a range to those of the node, or takes it away: how many indexes are others.
const SELECTION_COMMIT_SELECT: i32 = 28;
const SELECTION_COMMIT_DESELECT: i32 = 29;
/// What FerroUI does itself where the member of .NET is overridden and calls the one of its base class: for items that came, how far the indexes
/// behind them move.
const SELECTION_ON_ITEMS_ADDED: i32 = 30;
const SELECTION_ON_SOURCE_RESET: i32 = 31;
const SELECTION_ON_SELECTION_REMOVED: i32 = 32;
/// The first index that moved, after `SELECTION_ON_ITEMS_ADDED` was asked of .NET.
const SELECTION_SHIFT_INDEX: i32 = 33;

// Of the one of a control only.
/// .NET has something to select when the updates that run end: it begins one of its own, and is told when the others are over (`UPDATED`).
const SELECTION_WAIT: i32 = 34;
/// Selects the items an application put into the control itself that are elements marked as selected, where none is selected.
const SELECTION_SELECT_MARKED: i32 = 35;

const OVERRIDES_RESET: i32 = 1;
const OVERRIDES_REMOVED: i32 = 2;
const OVERRIDES_ADDED: i32 = 4;

// What happens to it (`selection_changed` in `bridge.json`).
const TOLD_CHANGED: i32 = 0;
const TOLD_RESET: i32 = 1;
const TOLD_LOST: i32 = 2;
/// The indexes from the first number on are others by the second.
const TOLD_INDEXES: i32 = 3;
/// The items are others, for a class that overrides what FerroUI does then.
const TOLD_SOURCE_RESET: i32 = 4;
/// As many items as the second number says left at the first one, for a class that overrides what FerroUI does then, with those of them that were
/// selected.
const TOLD_REMOVED: i32 = 5;
// The property of this name is another one.
const TOLD_SELECTED_INDEX: i32 = 6;
const TOLD_SELECTED_ITEM: i32 = 7;
const TOLD_ANCHOR_INDEX: i32 = 8;
const TOLD_SELECTED_INDEXES: i32 = 9;
const TOLD_SELECTED_ITEMS: i32 = 10;
const TOLD_SINGLE_SELECT: i32 = 11;
/// The items are those of another source.
const TOLD_SOURCE: i32 = 12;

/// Those that left are named by their places among the items that leave.
const CHANGE_LEAVING: i32 = 1;
/// What they were is not known any more.
const CHANGE_UNKNOWN: i32 = 2;
/// The selected index and the selected item may be others.
const CHANGE_WITH_PROPERTIES: i32 = 4;
/// The list of the selected items follows it: that did not make the change.
const CHANGE_LISTED: i32 = 8;

/// The properties of a model with their numbers.
const PROPERTIES: [(i32, &str); 7] = [
    (TOLD_SELECTED_INDEX, "SelectedIndex"),
    (TOLD_SELECTED_ITEM, "SelectedItem"),
    (TOLD_ANCHOR_INDEX, "AnchorIndex"),
    (TOLD_SELECTED_INDEXES, "SelectedIndexes"),
    (TOLD_SELECTED_ITEMS, "SelectedItems"),
    (TOLD_SINGLE_SELECT, "SingleSelect"),
    (TOLD_SOURCE, "Source"),
];

/// No item .NET has.
const UNKNOWN: i32 = i32::MIN;

ferroui_base::ferro_thread_local! {
    static LISTENING: Cell<bool> = const { Cell::new(false) };
    /// The index of a model that selects one, as a range .NET reads.
    static ONE: Cell<IndexRange> = Cell::new(IndexRange::from_index(-1));
}

/// Tells .NET the selections of its controls from now on.
pub(crate) fn listen() {
    if !LISTENING.with(|listening| listening.replace(true)) {
        binding::set_hooks(&Hooks {
            is_own: |control| peer_data(control).is_some_and(|data| !data.is_null()),
            selection: |control, change| tell(control.upcast(), change),
            tree_selection: tell_tree,
            copied,
            updates: |control, count| {
                if record_of(control.upcast()).is_some_and(|record| record.updates(count)) {
                    tell_element(control.upcast(), UPDATED, [std::ptr::null(); 3]);
                }
            },
            item: || Rc::new(ItemBinding),
            bound: |target, property, from| bound(target, property, from, property),
            command_source: crate::managed_interfaces::command_source,
        });
    }
}

/// Tells .NET by the ranges.
fn send(object: &FerroObject, what: i32, joined: &[IndexRange], left: &[IndexRange], flags: i32) {
    let Some((data, calls)) = peer_data(object).zip(callbacks()) else { return };
    // SAFETY: .NET gave the function and the data; a range is two numbers, and the ranges live through the call.
    unsafe { (calls.selection_changed)(data, what, joined.as_ptr().cast(), joined.len() as i32, left.as_ptr().cast(), left.len() as i32, flags) };
}

/// Tells .NET two numbers, and with them ranges of what left.
fn send_numbers(object: &FerroObject, what: i32, numbers: [i32; 2], left: &[IndexRange]) {
    let Some((data, calls)) = peer_data(object).zip(callbacks()) else { return };
    // SAFETY: as above.
    unsafe { (calls.selection_changed)(data, what, numbers.as_ptr(), 1, left.as_ptr().cast(), left.len() as i32, 0) };
}

/// Something happened to the selection of a control, or to the one of an object of its own.
fn tell(object: &FerroObject, change: SelectionChange<'_>) {
    match change {
        SelectionChange::Changed { joined, left, gone, is_known, has_properties } => {
            let is_listed = control_of(object).is_some_and(binding::is_listed);
            let flags = if has_properties { CHANGE_WITH_PROPERTIES } else { 0 } | if is_listed { CHANGE_LISTED } else { 0 };
            match gone {
                Some(gone) => send(object, TOLD_CHANGED, joined, &places(gone), flags | CHANGE_LEAVING),
                None => send(object, TOLD_CHANGED, joined, left, if is_known { flags } else { flags | CHANGE_UNKNOWN }),
            }
        }
        SelectionChange::Property(name) => {
            if let Some((number, _)) = PROPERTIES.iter().find(|(_, known)| *known == name) {
                send(object, *number, &[], &[], 0);
            }
        }
        SelectionChange::Indexes { start, delta } => send_numbers(object, TOLD_INDEXES, [start, delta], &[]),
        SelectionChange::Reset => send(object, TOLD_RESET, &[], &[], 0),
        SelectionChange::Lost => send(object, TOLD_LOST, &[], &[], 0),
    }
}

/// The places of items among those that leave, as ranges.
fn places(items: &[Option<BoxedValue>]) -> Vec<IndexRange> {
    let mut ranges: Vec<IndexRange> = Vec::new();
    for item in items {
        let leaves = item.as_ref().and_then(|item| item.downcast_ref::<ManagedItem>()).and_then(ManagedItem::leaves);
        // An item of FerroUI, as a page of its own list, has no place .NET knows: one behind all of them.
        let place = leaves.map_or_else(|| (-1i32).wrapping_sub(place_of(item)).min(i32::MAX - 1), |(place, _)| place);
        match ranges.last_mut() {
            Some(last) if last.end().checked_add(1) == Some(place) => *last = IndexRange::new(last.begin(), place),
            _ => ranges.push(IndexRange::from_index(place)),
        }
    }
    ranges
}

/// The index of an item, `-1 - n` for the `n`-th of those that leave the items with the change that is being told.
pub(crate) fn place_of(item: &Option<BoxedValue>) -> i32 {
    let Some(item) = item else { return UNKNOWN };
    match item.downcast_ref::<Place>() {
        Some(place) => place.0,
        None => item.downcast_ref::<ManagedItem>().and_then(ManagedItem::place_now).unwrap_or(UNKNOWN),
    }
}

/// The selection of a tree changed: each item has a number of its control among those .NET is told first. Where all items of a control are others at
/// once, the ones that were selected have no place any more: .NET is told those that still are instead, and their number as `-1 - n`.
fn tell_tree(tree: &TreeView, removed: &[Option<BoxedValue>], added: &[Option<BoxedValue>]) {
    let Some((data, calls)) = peer_data(tree.upcast()).zip(callbacks()) else { return };
    let mut owners: Vec<*mut c_void> = Vec::new();
    let mut places = Vec::new();
    let stay = removed.iter().any(|item| place_of(item) == UNKNOWN).then(|| tree.selected_items().snapshot());
    let stay = stay.as_ref().map(|all| {
        let number = |item: &Option<BoxedValue>| item.as_ref().and_then(|item| item.downcast_ref::<ManagedItem>()).map(ManagedItem::number);
        let came: HashSet<i64> = added.iter().filter_map(number).collect();
        let is_there = |item: &&Option<BoxedValue>| number(item).map_or_else(|| !added.contains(item), |number| !came.contains(&number));
        all.iter().filter(is_there).cloned().collect::<Vec<_>>()
    });
    let others = stay.as_deref().unwrap_or(removed);
    for item in added.iter().chain(others) {
        let owner = item.as_ref().and_then(|item| item.downcast_ref::<ManagedItem>()).map_or(std::ptr::null_mut(), ManagedItem::owner_data);
        // The next ones of the same control are often behind it: a control that comes again has another number.
        if owners.last() != Some(&owner) {
            owners.push(owner);
        }
        places.extend([owners.len() as i32 - 1, place_of(item)]);
    }
    let number = if stay.is_some() { -1 - others.len() as i32 } else { others.len() as i32 };
    // SAFETY: .NET gave the function and the data; the lists live through the call.
    unsafe { (calls.tree_selection_changed)(data, owners.as_ptr().cast(), owners.len() as i32, places.as_ptr(), added.len() as i32, number) };
}

/// Selects rows of a tree: one change, of which .NET is told once. The first `others` of them are selected no more; with -1, all that are
/// selected are not. A row that is not shown yet is one of its owner's items ([`item_that_is`]). UI thread only.
///
/// # Safety
/// `rows` has `count` handles.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_tree_select(tree: FerroHandle, rows: *const FerroHandle, count: i32, others: i32) -> FerroStatus {
    crate::changes::take_first!();
    let Some(tree) = object_of(tree).and_then(|object| object.cast::<TreeView>()) else { return FERRO_BAD_HANDLE };
    // SAFETY: the caller's.
    let rows = if count > 0 { unsafe { std::slice::from_raw_parts(rows, count as usize) } } else { &[] };
    let controls = |rows: &[FerroHandle]| rows.iter().filter_map(|row| object_of(*row)?.cast()).collect::<Vec<_>>();
    let (others, rows) = match usize::try_from(others) {
        Ok(others) if others <= rows.len() => (Some(controls(&rows[..others])), controls(&rows[others..])),
        Ok(_) => return FERRO_INVALID_ARGUMENT,
        Err(_) => (None, controls(rows)),
    };
    status_of(|| tree.select_rows(&rows, others.as_deref(), item_that_is))
}

fn control_of(object: &FerroObject) -> Option<&SelectingItemsControl> {
    object.downcast_ref::<SelectingItemsControl>()
}

/// Reads the model of FerroUI a control or an object of its own has. `None` for a control without one, or with the model of an application, which
/// is one of .NET that this must not call.
fn with_model<R>(object: &FerroObject, read: impl FnOnce(&SelectionModel<BoxedValue>) -> R) -> Option<R> {
    if let Some(selection) = object.downcast_ref::<ManagedSelection>() {
        return Some(read(&selection.model));
    }
    let model = binding::model_of(control_of(object)?)?;
    model.as_internal_selection_model().map(|own| read(own))
}

/// What a selection is, by the numbers above. It calls nothing.
fn read(model: &SelectionModel<BoxedValue>, what: i32, first: i32, last: i32) -> i32 {
    // A class of an application may have it keep no ranges.
    let is_known = model.single_select() || model.node().ranges_enabled();
    match what {
        SELECTION_SELECTED_INDEX => model.selected_index(),
        SELECTION_ANCHOR_INDEX => model.anchor_index(),
        SELECTION_COUNT if is_known => model.count() as i32,
        SELECTION_SINGLE_SELECT => i32::from(model.single_select()),
        SELECTION_IS_SELECTED if is_known => i32::from(model.is_selected(first)),
        SELECTION_SELECTED_AT => match binding::selected(model) {
            Selected::One(index) => index,
            // A leaf refuses nothing: that would have the loop of the application look for it.
            Selected::Many(ranges) if (0..IndexRange::get_count(&ranges)).contains(&first) => IndexRange::get_at(&ranges, first),
            Selected::Many(_) => -1,
        },
        SELECTION_RANGES_ENABLED => i32::from(model.node().ranges_enabled()),
        SELECTION_COMMIT_SELECT => model.node().commit_select(first, last),
        SELECTION_COMMIT_DESELECT => model.node().commit_deselect(first, last),
        SELECTION_ON_ITEMS_ADDED => model.base_on_items_added(first, changed(last)).shift_delta,
        _ => 0,
    }
}

/// What a selection is, by the numbers above. The two that commit a range to the node, and the one that moves its indexes for `last` items that
/// came at `first`, change nothing else. It calls nothing. UI thread only.
///
/// # Safety
/// `object` is an object of FerroUI.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_selection_of(object: *const FerroObject, what: i32, first: i32, last: i32) -> i32 {
    let _leaf = leaf();
    // SAFETY: the caller's.
    let object = unsafe { &*object };
    with_model(object, |model| read(model, what, first, last)).unwrap_or_else(|| match what {
        SELECTION_SINGLE_SELECT => control_of(object).map_or(1, |control| i32::from(!control.selection_mode().contains(SelectionMode::MULTIPLE))),
        SELECTION_COUNT | SELECTION_IS_SELECTED => 0,
        _ => -1,
    })
}

/// The ranges of what is selected: they are there until the selection changes, and `count` gets how many there are. It calls nothing. UI thread
/// only.
///
/// # Safety
/// `object` is an object of FerroUI, `count` is writable.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_selection_ranges(object: *const FerroObject, count: *mut i32) -> *const IndexRange {
    let _leaf = leaf();
    // SAFETY: the caller's.
    let (first, length) = match with_model(unsafe { &*object }, binding::selected) {
        None | Some(Selected::One(-1)) => (std::ptr::null(), 0),
        Some(Selected::One(index)) => ONE.with(|one| {
            one.set(IndexRange::from_index(index));
            (one.as_ptr().cast_const(), 1)
        }),
        // The model keeps them.
        Some(Selected::Many(ranges)) => (ranges.as_ptr(), ranges.len()),
    };
    // SAFETY: the caller's.
    unsafe { count.write(length as i32) };
    first
}

/// Changes a selection, by the numbers above. An object of its own has `count` items now. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_selection_do(object: FerroHandle, what: i32, first: i32, last: i32, count: i32) -> FerroStatus {
    crate::changes::take_first!();
    let Some(object) = object_of(object) else {
        return FERRO_BAD_HANDLE;
    };
    if let Some(selection) = object.downcast_ref::<ManagedSelection>() {
        return status_of(|| selection.change(what, first, last, count));
    }
    let Some(control) = object.cast::<SelectingItemsControl>() else {
        return FERRO_BAD_HANDLE;
    };
    let apply = || match what {
        SELECTION_BEGIN_UPDATE => binding::begin_update(&control),
        SELECTION_END_UPDATE => binding::end_update(&control),
        SELECTION_SELECT_FIRST => binding::select_first(&control),
        SELECTION_WAIT => {
            binding::begin_update(&control);
            record_of((*control).upcast()).into_iter().for_each(Record::wait);
        }
        SELECTION_SELECT_MARKED => binding::select_marked(&control, &marked_items(&control)),
        SELECTION_TAKE_SOURCE => {
            select_wanted(&control);
            binding::take_source(&control);
        }
        _ => {
            let model = binding::own_model(&control);
            let Some(own) = model.as_internal_selection_model() else { return };
            if what == SELECTION_WATCH {
                binding::watch(own, first != 0);
            } else {
                change(own, what, first, last);
            }
        }
    };
    status_of(|| binding::told(&control, apply))
}

/// Has .NET take part in the selection of a control by an event, and select what is marked where it does not follow its tree itself.
///
/// # Safety
/// `table` is the table of a selecting control.
pub(crate) unsafe fn patch(table: *mut u8, hooks: u32) {
    if hooks & HOOK_TREES == 0 {
        // SAFETY: the caller's; a table starts with that of its base.
        let styled = unsafe { &mut *(table as *mut <StyledElement as ObjectType>::VTable) };
        let mut cold = *styled.cold;
        cold.on_initialized = initialized_slot;
        styled.cold = Box::leak(Box::new(cold));
    }
    if hooks & HOOK_SELECTING != 0 {
        // SAFETY: the caller's.
        crate::by_event::selecting::patch(unsafe { &mut *(table as *mut <SelectingItemsControl as ObjectType>::VTable) });
    }
}

/// Has .NET take part in the selection of a tree by an event.
///
/// # Safety
/// `table` is the table of a tree view.
pub(crate) unsafe fn patch_tree(table: *mut u8, hooks: u32) {
    if hooks & HOOK_SELECTING != 0 {
        // SAFETY: the caller's.
        crate::by_event::tree::patch(unsafe { &mut *(table as *mut <TreeView as ObjectType>::VTable) });
    }
}

/// What a control does that is initialized, where .NET does nothing itself then: a class that does has it done by `SELECTION_SELECT_MARKED`.
fn initialized_slot(this: &StyledElement) {
    (original_table(this).cold.on_initialized)(this);
    if let Some(control) = control_of(this.upcast()) {
        binding::select_marked(control, &marked_items(control));
    }
}

/// Gives a control the model of an application: one of FerroUI (the object `model`), or one of .NET (`model` is the control itself). Null is a new
/// one of its own. UI thread only.
///
/// # Safety
/// `model` is an object of FerroUI, or null.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_selection_give(control: FerroHandle, model: *const FerroObject) -> FerroStatus {
    crate::changes::take_first!();
    let Some(control) = object_of(control).and_then(|object| object.cast::<SelectingItemsControl>()) else {
        return FERRO_BAD_HANDLE;
    };
    // SAFETY: the caller's.
    let model = unsafe { model.as_ref() };
    let own = model.and_then(|model| model.downcast_ref::<ManagedSelection>()).map(|selection| selection.model.clone());
    status_of(|| binding::told(&control, || control.set_selection(model.map(|_| ManagedModel::new(&control, own)))))
}

/// Has the own model of a control select other items in one change, as the list .NET has of them is another one: the first `left` indexes leave the
/// selection, or all do with `is_all`, and then those behind them join it. An index of -1 is none. UI thread only.
///
/// # Safety
/// `indexes` has `count` numbers.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_selection_take(control: FerroHandle, indexes: *const i32, count: i32, left: i32, is_all: bool) -> FerroStatus {
    crate::changes::take_first!();
    let Some(control) = object_of(control).and_then(|object| object.cast::<SelectingItemsControl>()) else {
        return FERRO_BAD_HANDLE;
    };
    // SAFETY: the caller's.
    let Some((left, joined)) = (unsafe { two_lists(indexes, left, count - left) }) else {
        return FERRO_INVALID_ARGUMENT;
    };
    status_of(|| {
        binding::told(&control, || {
            binding::select_listed(&control, |model| {
                let there = |index: &&i32| **index >= 0;
                if is_all {
                    model.clear();
                }
                left.iter().filter(there).for_each(|index| model.deselect(*index));
                joined.iter().filter(there).for_each(|index| model.select(*index));
            });
        });
    })
}

/// Two lists of numbers that lie behind one another.
///
/// # Safety
/// `numbers` has `first + second` of them.
unsafe fn two_lists<'a>(numbers: *const i32, first: i32, second: i32) -> Option<(&'a [i32], &'a [i32])> {
    let (first, second) = (usize::try_from(first).ok()?, usize::try_from(second).ok()?);
    if first + second == 0 {
        return Some((&[], &[]));
    }
    // SAFETY: the caller's.
    Some(unsafe { std::slice::from_raw_parts(numbers, first + second) }.split_at(first))
}

// ---- a selection of its own ---------------------------------------------------------------------------------------------

/// An item of .NET a selection of its own knows by its place, or -1 - n for the n-th of those that leave.
#[derive(Clone, Debug, PartialEq)]
struct Place(i32);

ferroui_base::styled_value!(Place);

/// The items of .NET by their places: how many there are, .NET says before each change.
struct Places(Rc<Cell<usize>>);

impl IItemsList for Places {
    fn count(&self) -> usize {
        self.0.get()
    }

    fn get_at(&self, index: usize) -> Option<BoxedValue> {
        Some(Rc::new(Place(index as i32)))
    }

    fn index_of(&self, item: &Option<BoxedValue>) -> i32 {
        place_of(item).max(-1)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The items that leave with a change.
struct Leaving;

impl IItemsList for Leaving {
    fn count(&self) -> usize {
        0
    }

    fn get_at(&self, index: usize) -> Option<BoxedValue> {
        Some(Rc::new(Place(-1 - index as i32)))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The `count` items of a change: only those that leave are read.
fn changed(count: i32) -> ItemsView<'static> {
    ItemsView::window(&Leaving, 0, usize::try_from(count).unwrap_or(0))
}

/// The selection of a model an application makes, or of a class of its own that derives from that or from a node of it. .NET has the items, and is
/// asked for what its class overrides.
#[repr(C)]
pub struct ManagedSelection {
    base: FerroObject,
    model: Rc<SelectionModel<BoxedValue>>,
    members: Rc<Members>,
    count: Rc<Cell<usize>>,
}

ferroui_base::ferro_class!(ManagedSelection: FerroObject);
ferroui_base::ferro_class_info!(ManagedSelection { new: ManagedSelection::new });

impl FerroObjectImpl for ManagedSelection {}

/// What .NET hears of a selection of its own, and the members its class overrides.
#[derive(Default)]
struct Members {
    object: RefCell<Option<WeakRef<FerroObject>>>,
    is_watched: Cell<bool>,
    overrides: Cell<i32>,
    /// The selected items that left with the change .NET is told.
    leaving: RefCell<Vec<Option<BoxedValue>>>,
}

impl Members {
    fn object(&self) -> Option<Ref<FerroObject>> {
        self.object.borrow().as_ref().and_then(WeakRef::upgrade)
    }

    fn overrides(&self, member: i32) -> bool {
        self.overrides.get() & member != 0
    }

    fn tell(&self, change: SelectionChange<'_>) {
        let is_heard = match change {
            SelectionChange::Property(name) => name == "Source" || self.is_watched.get(),
            SelectionChange::Indexes { .. } => self.is_watched.get(),
            _ => true,
        };
        if let Some(object) = self.object().filter(|_| is_heard) {
            tell(&object, change);
        }
    }
}

impl SelectionModelImpl<BoxedValue> for Members {
    fn on_source_reset(&self, model: &SelectionModel<BoxedValue>) {
        match self.object().filter(|_| self.overrides(OVERRIDES_RESET)) {
            Some(object) => send(&object, TOLD_SOURCE_RESET, &[], &[], 0),
            None => model.base_on_source_reset(),
        }
    }

    fn on_selection_removed(&self, model: &SelectionModel<BoxedValue>, index: i32, count: i32, deselected_items: Vec<Option<BoxedValue>>) {
        let Some(object) = self.object().filter(|_| self.overrides(OVERRIDES_REMOVED)) else {
            return model.base_on_selection_removed(index, count, deselected_items);
        };
        let left = places(&deselected_items);
        self.leaving.replace(deselected_items);
        send_numbers(&object, TOLD_REMOVED, [index, count], &left);
        self.leaving.take();
    }

    fn on_items_added(&self, model: &SelectionModel<BoxedValue>, index: i32, items: ItemsView<'_>) -> CollectionChangeState<BoxedValue> {
        let Some(object) = self.object().filter(|_| self.overrides(OVERRIDES_ADDED)) else {
            return model.base_on_items_added(index, items);
        };
        let shift_delta = ask(&object, SELECTION_ON_ITEMS_ADDED, index, items.len() as i32);
        CollectionChangeState { shift_index: ask(&object, SELECTION_SHIFT_INDEX, 0, 0), shift_delta, removed_items: None }
    }
}

impl ManagedSelection {
    fn new() -> Ref<Self> {
        let members = Rc::new(Members::default());
        let object = ferroui_base::instantiate(Self {
            base: FerroObject::construct(),
            model: SelectionModel::new(),
            members: members.clone(),
            count: Rc::default(),
        });
        let this: Ref<FerroObject> = object.clone().upcast();
        members.object.replace(Some(this.downgrade()));
        let derived: Rc<dyn SelectionModelImpl<BoxedValue>> = members.clone();
        object.model.set_derived(Rc::downgrade(&derived));
        binding::follow(&object.model, Rc::new(move |change: SelectionChange<'_>| members.tell(change)));
        object
    }

    fn change(&self, what: i32, first: i32, last: i32, count: i32) {
        self.count.set(usize::try_from(count).unwrap_or(0));
        match what {
            SELECTION_SET_SOURCE => {
                let wanted = wanted_places();
                if first != 0 && !wanted.is_empty() && self.model.source().is_none() {
                    binding::select_with_source(&self.model, ItemsSource::from_items(wanted.into_iter().map(|place| Some(Rc::new(Place(place)) as BoxedValue))));
                }
                self.model.set_source((first != 0).then(|| ItemsSource::new(Rc::new(Places(self.count.clone())))));
            }
            SELECTION_WATCH => self.members.is_watched.set(first != 0),
            SELECTION_OVERRIDES => self.members.overrides.set(first),
            SELECTION_ON_SOURCE_RESET => self.model.base_on_source_reset(),
            SELECTION_ON_SELECTION_REMOVED => {
                let left = self.members.leaving.take();
                self.model.base_on_selection_removed(first, last, left);
            }
            _ => change(&self.model, what, first, last),
        }
    }

    /// The items changed: those that are selected get their new indexes, and those that left are no longer selected. .NET says before that a change
    /// starts and afterwards that it is finished (`SELECTION_ON_SOURCE_COLLECTION_CHANGE_*`).
    pub(crate) fn items_changed(&self, change: ItemsChange) -> FerroStatus {
        let action = match change.action {
            0 => NotifyCollectionChangedAction::Add,
            1 => NotifyCollectionChangedAction::Remove,
            2 => NotifyCollectionChangedAction::Replace,
            3 => NotifyCollectionChangedAction::Move,
            _ => NotifyCollectionChangedAction::Reset,
        };
        status_of(|| {
            self.count.set(usize::try_from(change.count).unwrap_or(0));
            self.model.base_on_source_collection_changed(&ItemsChangedEventArgs {
                action,
                new_items: changed(change.new_count),
                old_items: changed(change.old_count),
                new_starting_index: change.new_index,
                old_starting_index: change.old_index,
            });
        })
    }
}

/// Makes the selection of a model that belongs to no control: its handle. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_selection_new() -> FerroHandle {
    handle_of(ManagedSelection::new().upcast()).unwrap_or_default()
}

// ---- one item ------------------------------------------------------------------------------------------------------------

/// An item .NET selects, and what comes of it.
#[repr(C)]
pub struct Selecting {
    /// The index to select, -1 for none; then the one that is selected.
    pub index: i32,
    /// Whether .NET is told what happens to the selection, as somebody there hears it; then whether it was told, as somebody here hears `value`.
    pub is_told: i32,
    /// The property that has the value of the selected item in .NET, or null: .NET writes it after a change it was not told of.
    pub value: *const FerroProperty,
    /// Where the object is that this property has now, for .NET to put the other one there. Null where the property needs a write: it has none, or
    /// one that something else gave it or has a copy of. It is good until FerroUI is called again.
    pub place: *mut Form,
}

/// Selects one item of a control, or none. UI thread only.
///
/// # Safety
/// `control` is an object of FerroUI, `selecting` can be read and written, and its `value` is a property or null.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_select(control: *const FerroObject, selecting: *mut Selecting) -> FerroStatus {
    crate::changes::take_first!();
    // SAFETY: the caller's.
    let (Some(control), selecting) = (unsafe { (control_of(&*control), &mut *selecting) }) else {
        return FERRO_BAD_HANDLE;
    };
    let control = control.to_ref();
    status_of(|| {
        // SAFETY: the caller's; a property lives as long as the program.
        let value: Option<&'static FerroProperty> = unsafe { selecting.value.as_ref() };
        let is_told = selecting.is_told != 0 || value.is_some_and(|value| ferroui_base::language_binding::is_watched((*control).upcast(), value));
        selecting.is_told = i32::from(is_told);
        selecting.index = binding::select(&control, selecting.index, !is_told);
        let place = value.filter(|&value| !is_told && control.value_is_overridden(value)).and_then(FerroProperty::as_styled::<ManagedObject>);
        selecting.place = place.map_or(std::ptr::null_mut(), |value| control.get_value(value).only_place());
    })
}

/// Changes a model by the numbers above that are of every one.
fn change(model: &SelectionModel<BoxedValue>, what: i32, first: i32, last: i32) {
    match what {
        SELECTION_SET_SELECTED_INDEX => model.set_selected_index(first),
        SELECTION_SET_ANCHOR_INDEX => model.set_anchor_index(first),
        SELECTION_SET_SINGLE_SELECT => model.set_single_select(first != 0),
        SELECTION_SET_RANGES_ENABLED => model.node().set_ranges_enabled(first != 0),
        SELECTION_BEGIN_BATCH_UPDATE => model.begin_batch_update(),
        SELECTION_END_BATCH_UPDATE => model.end_batch_update(),
        SELECTION_SELECT => model.select(first),
        SELECTION_DESELECT => model.deselect(first),
        SELECTION_SELECT_RANGE => model.select_range(first, last),
        SELECTION_DESELECT_RANGE => model.deselect_range(first, last),
        SELECTION_SELECT_ALL => model.select_all(),
        SELECTION_CLEAR => model.clear(),
        SELECTION_ON_SOURCE_COLLECTION_CHANGE_STARTED => model.base_on_source_collection_change_started(),
        SELECTION_ON_SOURCE_COLLECTION_CHANGE_FINISHED => model.base_on_source_collection_change_finished(),
        _ => {}
    }
}

/// Has the model of a control that has no source yet select the items .NET waits for, as soon as it gets one.
pub(crate) fn select_wanted(control: &SelectingItemsControl) {
    let owner: &FerroObject = control.upcast();
    let Some(wanted) = wanted_items(owner_of(owner)) else { return };
    let model = binding::own_model(control);
    if let Some(own) = model.as_internal_selection_model().filter(|_| model.source().is_none()) {
        binding::select_with_source(own, ItemsSource::from(Rc::new(ferroui_base::collections::FerroList::from_items(wanted))));
    }
}

/// Something happened to the model of an application a control has, by the numbers of `selection_changed`: the indexes of those that joined
/// it, which are the first `joined`, and behind them of those that left. UI thread only.
///
/// # Safety
/// `indexes` has `count` numbers.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_selection_event(control: FerroHandle, what: i32, indexes: *const i32, count: i32, joined: i32) -> FerroStatus {
    crate::changes::take_first!();
    let Some(control) = object_of(control) else {
        return FERRO_BAD_HANDLE;
    };
    // SAFETY: the caller's.
    let Some((joined, left)) = (unsafe { two_lists(indexes, joined, count - joined) }) else {
        return FERRO_INVALID_ARGUMENT;
    };
    let (joined, left) = (joined.to_vec(), left.to_vec());
    status_of(|| {
        let Some(events) = EVENTS.with(|all| all.borrow().get(&address_of(&control)).and_then(Weak::upgrade)) else { return };
        match what {
            TOLD_CHANGED => {
                let list = |items: Vec<i32>| Some(Rc::new(ReadOnlySelectionList::new(items)) as Rc<dyn IReadOnlySelectionList<i32>>);
                let none = || Some(Rc::new(ReadOnlySelectionList::new(Vec::new())) as Rc<dyn IReadOnlySelectionList<Option<BoxedValue>>>);
                let args = SelectionModelSelectionChangedEventArgsOf::<BoxedValue>::new(list(left), list(joined), none(), none());
                for (_, handler) in events.selection_changed.snapshot().iter() {
                    handler(&args);
                }
            }
            TOLD_LOST => {
                for (_, handler) in events.lost.snapshot().iter() {
                    handler();
                }
            }
            _ => {
                if let Some((_, name)) = PROPERTIES.iter().find(|(number, _)| *number == what) {
                    events.changed.raise(name);
                }
            }
        }
    })
}

/// What .NET knew of a control is gone with its object.
pub(crate) fn forget(address: usize) {
    EVENTS.with(|all| all.borrow_mut().remove(&address));
}

/// What the control hears of a model of an application.
struct ModelEvents {
    changed: Event<str>,
    selection_changed: HandlerList<dyn Fn(&dyn SelectionModelSelectionChangedEventArgs)>,
    lost: HandlerList<dyn Fn()>,
}

ferroui_base::ferro_thread_local! {
    /// The events of the models of .NET, by the address of the control that has one.
    static EVENTS: RefCell<crate::managed::Addresses<Weak<ModelEvents>>> = RefCell::default();
}

/// The model of an application a control of .NET has: one of FerroUI, or .NET is asked for it. Its items are those of the control, and .NET tells the
/// control what happens to it.
struct ManagedModel {
    control: WeakRef<FerroObject>,
    own: Option<Rc<SelectionModel<BoxedValue>>>,
    events: Rc<ModelEvents>,
}

/// Asks the .NET object of an object, by the numbers above.
fn ask(object: &FerroObject, what: i32, first: i32, last: i32) -> i32 {
    let Some((data, calls)) = peer_data(object).zip(callbacks()) else { return -1 };
    // SAFETY: .NET gave the function and the data.
    unsafe { (calls.selection_call)(data, what, first, last) }
}

/// A handler that goes with the model.
struct Kept;

impl IDisposable for Kept {
    fn dispose(&self) {}
}

impl ManagedModel {
    fn new(control: &Ref<SelectingItemsControl>, own: Option<Rc<SelectionModel<BoxedValue>>>) -> Rc<dyn ISelectionModel> {
        let control: Ref<FerroObject> = control.clone().upcast();
        let events = Rc::new(ModelEvents { changed: Event::new(), selection_changed: HandlerList::new(), lost: HandlerList::new() });
        crate::records::hold(&control);
        EVENTS.with(|all| all.borrow_mut().insert(address_of(&control), Rc::downgrade(&events)));
        Rc::new(Self { control: control.downgrade(), own, events })
    }

    fn ask(&self, what: i32, first: i32, last: i32) -> i32 {
        match &self.own {
            Some(own) if what <= SELECTION_SELECTED_AT => read(own, what, first, last),
            Some(own) => {
                change(own, what, first, last);
                1
            }
            None => self.control.upgrade().map_or(-1, |control| ask(&control, what, first, last)),
        }
    }

    fn indexes(&self) -> Vec<i32> {
        (0..self.ask(SELECTION_COUNT, 0, 0)).map(|place| self.ask(SELECTION_SELECTED_AT, place, 0)).collect()
    }

    fn item(&self, index: i32) -> Option<BoxedValue> {
        let items = items_of(address_of(&*self.control.upgrade()?))?;
        let item = usize::try_from(index).ok().and_then(|index| items.snapshot().get(index).cloned())?;
        Some(Rc::new(item) as BoxedValue)
    }
}

impl INotifyPropertyChanged for ManagedModel {
    fn property_changed(&self) -> &Event<str> {
        &self.events.changed
    }
}

impl ISelectionModel for ManagedModel {
    /// .NET gives the model its source.
    fn source(&self) -> Option<ItemsSource> {
        None
    }

    fn set_source(&self, _value: Option<ItemsSource>) {}

    fn single_select(&self) -> bool {
        self.ask(SELECTION_SINGLE_SELECT, 0, 0) != 0
    }

    fn set_single_select(&self, value: bool) {
        self.ask(SELECTION_SET_SINGLE_SELECT, i32::from(value), 0);
    }

    fn selected_index(&self) -> i32 {
        self.ask(SELECTION_SELECTED_INDEX, 0, 0)
    }

    fn set_selected_index(&self, value: i32) {
        self.ask(SELECTION_SET_SELECTED_INDEX, value, 0);
    }

    fn selected_indexes(&self) -> Rc<dyn IReadOnlySelectionList<i32>> {
        Rc::new(ReadOnlySelectionList::new(self.indexes()))
    }

    fn selected_item(&self) -> Option<BoxedValue> {
        self.item(self.selected_index())
    }

    fn set_selected_item(&self, value: Option<BoxedValue>) {
        self.set_selected_index(value.map_or(-1, |value| place_of(&Some(value)).max(-1)));
    }

    fn selected_items(&self) -> Rc<dyn IReadOnlySelectionList<Option<BoxedValue>>> {
        Rc::new(ReadOnlySelectionList::new(self.indexes().into_iter().map(|index| self.item(index)).collect()))
    }

    fn anchor_index(&self) -> i32 {
        self.ask(SELECTION_ANCHOR_INDEX, 0, 0)
    }

    fn set_anchor_index(&self, value: i32) {
        self.ask(SELECTION_SET_ANCHOR_INDEX, value, 0);
    }

    fn count(&self) -> usize {
        usize::try_from(self.ask(SELECTION_COUNT, 0, 0)).unwrap_or(0)
    }

    fn indexes_changed(&self, _handler: Rc<dyn Fn(&SelectionModelIndexesChangedEventArgs)>) -> Rc<dyn IDisposable> {
        Rc::new(Kept)
    }

    fn selection_changed(&self, handler: Rc<dyn Fn(&dyn SelectionModelSelectionChangedEventArgs)>) -> Rc<dyn IDisposable> {
        self.events.selection_changed.add(handler);
        Rc::new(Kept)
    }

    fn lost_selection(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.events.lost.add(handler);
        Rc::new(Kept)
    }

    fn source_reset(&self, _handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        Rc::new(Kept)
    }

    fn begin_batch_update(&self) {
        self.ask(SELECTION_BEGIN_BATCH_UPDATE, 0, 0);
    }

    fn end_batch_update(&self) {
        self.ask(SELECTION_END_BATCH_UPDATE, 0, 0);
    }

    fn is_selected(&self, index: i32) -> bool {
        self.ask(SELECTION_IS_SELECTED, index, 0) != 0
    }

    fn select(&self, index: i32) {
        self.ask(SELECTION_SELECT, index, 0);
    }

    fn deselect(&self, index: i32) {
        self.ask(SELECTION_DESELECT, index, 0);
    }

    fn select_range(&self, start: i32, end: i32) {
        self.ask(SELECTION_SELECT_RANGE, start, end);
    }

    fn deselect_range(&self, start: i32, end: i32) {
        self.ask(SELECTION_DESELECT_RANGE, start, end);
    }

    fn select_all(&self) {
        self.ask(SELECTION_SELECT_ALL, 0, 0);
    }

    fn clear(&self) {
        self.ask(SELECTION_CLEAR, 0, 0);
    }
}
