//! The selection of a control of .NET is the one of FerroUI: .NET reads it where it is, by functions that call nothing, changes it with one
//! call each, and is told a change in one call, by the ranges of the indexes that joined it and left it. What an item is, .NET knows by
//! its index; one that leaves the items with the same change is named by its place among those that leave.
//!
//! A model an application makes itself is one of .NET. A control that is given one asks it by the same numbers ([`ManagedModel`]).

use crate::managed::{address_of, callbacks, items_of, owner_of, peer_data, status_of, wanted_items, ManagedItem};
use ferroui_base::data::model::{Event, INotifyPropertyChanged};
use ferroui_base::reactive::IDisposable;
use ferroui_base::utilities::HandlerList;
use ferroui_base::{BoxedValue, FerroObject, Ref, Upcast, WeakRef};
use ferroui_capi::{object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT};
use ferroui_controls::language_binding::{self as binding, Hooks, Selected, SelectionChange};
use ferroui_controls::primitives::SelectingItemsControl;
use ferroui_controls::selection::{
    ISelectionModel, IReadOnlySelectionList, IndexRange, ReadOnlySelectionList, SelectionModelIndexesChangedEventArgs, SelectionModelSelectionChangedEventArgs,
    SelectionModelSelectionChangedEventArgsOf,
};
use ferroui_controls::{ItemsSource, SelectionMode, TreeView};
use std::cell::Cell;
use std::ffi::c_void;
use std::rc::Rc;

// What is read of a selection (`FerroSelection` in .NET).
/// The selected index, or -1.
const INDEX: i32 = 0;
/// The index a range starts from.
const ANCHOR: i32 = 1;
/// How many are selected.
const COUNT: i32 = 2;
/// Whether only one can be.
const IS_SINGLE: i32 = 3;
/// Whether the one at an index is.
const IS_SELECTED: i32 = 4;
/// The index of the n-th that is.
const SELECTED_AT: i32 = 5;

// What is done to it.
const SET_INDEX: i32 = 6;
const SET_ANCHOR: i32 = 7;
const SET_SINGLE: i32 = 8;
const BEGIN: i32 = 9;
const END: i32 = 10;
const SELECT: i32 = 11;
const DESELECT: i32 = 12;
const SELECT_RANGE: i32 = 13;
const DESELECT_RANGE: i32 = 14;
const SELECT_ALL: i32 = 15;
const CLEAR: i32 = 16;

// What is done to the one of a control only.
/// Its items are those the control has now.
const TAKE_SOURCE: i32 = 17;
/// Holds back what changes (1) or commits it (0).
const HOLD: i32 = 18;
/// .NET hears every property, or no longer.
const WATCH: i32 = 19;
/// An update of the control begins, or all end.
const BEGIN_UPDATE: i32 = 20;
const END_UPDATE: i32 = 21;
/// Selects the first item where one is always selected.
const SELECT_FIRST: i32 = 22;
/// The control has the model of an application (1), or a new one of FerroUI (0).
const GIVE: i32 = 23;

// What happens to it (`selection_changed` in `bridge.json`).
const CHANGED: i32 = 0;
const RESET: i32 = 1;
const LOST: i32 = 2;
const INDEXES: i32 = 3;
/// With the number of the property in `PROPERTIES` added.
const PROPERTY: i32 = 8;

/// Those that left are named by their places among the items that leave.
const LEAVING: i32 = 1;
/// What they were is not known any more.
const UNKNOWN_ITEMS: i32 = 2;
/// The selected index and the selected item may be others.
const WITH_PROPERTIES: i32 = 4;

/// The properties of a model by their numbers.
const PROPERTIES: [&str; 7] = ["SelectedIndex", "SelectedItem", "AnchorIndex", "SelectedIndexes", "SelectedItems", "SingleSelect", "Source"];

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
        binding::set_hooks(&Hooks { is_own: |control| peer_data(control).is_some_and(|data| !data.is_null()), selection: tell, tree_selection: tell_tree });
    }
}

/// Something happened to the selection of a control.
fn tell(control: &SelectingItemsControl, change: SelectionChange<'_>) {
    let send = |what: i32, joined: &[IndexRange], left: &[IndexRange], flags: i32| {
        let Some((data, calls)) = peer_data(control.upcast()).zip(callbacks()) else { return };
        // SAFETY: .NET gave the function and the data; a range is two numbers, and the ranges live through the call.
        unsafe { (calls.selection_changed)(data, what, joined.as_ptr().cast(), joined.len() as i32, left.as_ptr().cast(), left.len() as i32, flags) };
    };
    match change {
        SelectionChange::Changed { joined, left, gone, is_known, has_properties } => {
            let flags = if has_properties { WITH_PROPERTIES } else { 0 };
            match gone {
                Some(gone) => send(CHANGED, joined, &places(gone), flags | LEAVING),
                None => send(CHANGED, joined, left, if is_known { flags } else { flags | UNKNOWN_ITEMS }),
            }
        }
        SelectionChange::Property(name) => {
            if let Some(number) = PROPERTIES.iter().position(|known| *known == name) {
                send(PROPERTY + number as i32, &[], &[], 0);
            }
        }
        SelectionChange::Indexes { start, delta } => {
            let numbers = [start, delta];
            if let Some((data, calls)) = peer_data(control.upcast()).zip(callbacks()) {
                // SAFETY: as above.
                unsafe { (calls.selection_changed)(data, INDEXES, numbers.as_ptr(), 1, std::ptr::null(), 0, 0) };
            }
        }
        SelectionChange::Reset => send(RESET, &[], &[], 0),
        SelectionChange::Lost => send(LOST, &[], &[], 0),
    }
}

/// The places of items among those that leave, as ranges.
fn places(items: &[Option<BoxedValue>]) -> Vec<IndexRange> {
    let mut ranges: Vec<IndexRange> = Vec::new();
    for item in items {
        let place = -1 - place_of(item);
        match ranges.last_mut() {
            Some(last) if last.end().checked_add(1) == Some(place) => *last = IndexRange::new(last.begin(), place),
            _ => ranges.push(IndexRange::from_index(place)),
        }
    }
    ranges
}

/// The index of an item, `-1 - n` for the `n`-th of those that leave the items with the change that is being told.
pub(crate) fn place_of(item: &Option<BoxedValue>) -> i32 {
    item.as_ref().and_then(|item| item.downcast_ref::<ManagedItem>()).and_then(ManagedItem::place_now).unwrap_or(UNKNOWN)
}

/// The selection of a tree changed: each item has the number of its control among those .NET is told first.
fn tell_tree(tree: &TreeView, removed: &[Option<BoxedValue>], added: &[Option<BoxedValue>]) {
    let Some((data, calls)) = peer_data(tree.upcast()).zip(callbacks()) else { return };
    let mut owners: Vec<*mut c_void> = Vec::new();
    let mut places = Vec::new();
    for item in added.iter().chain(removed) {
        let owner = item.as_ref().and_then(|item| item.downcast_ref::<ManagedItem>()).map_or(std::ptr::null_mut(), ManagedItem::owner_data);
        let number = owners.iter().position(|known| *known == owner).unwrap_or_else(|| {
            owners.push(owner);
            owners.len() - 1
        });
        places.extend([number as i32, place_of(item)]);
    }
    // SAFETY: .NET gave the function and the data; the lists live through the call.
    unsafe { (calls.tree_selection_changed)(data, owners.as_ptr().cast(), owners.len() as i32, places.as_ptr(), added.len() as i32, removed.len() as i32) };
}

fn control_of(object: &FerroObject) -> Option<&SelectingItemsControl> {
    object.downcast_ref::<SelectingItemsControl>()
}

/// What the selection of a control is, by the numbers above up to `IS_SELECTED`. It calls nothing. UI thread only.
///
/// # Safety
/// `control` is an object of FerroUI.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_selection_of(control: *const FerroObject, what: i32, index: i32) -> i32 {
    // SAFETY: the caller's.
    let Some(control) = control_of(unsafe { &*control }) else { return -1 };
    // The model of an application is one of .NET, which this must not call.
    let Some(model) = binding::model_of(control).filter(|model| model.as_internal_selection_model().is_some()) else {
        return match what {
            IS_SINGLE => i32::from(!control.selection_mode().contains(SelectionMode::MULTIPLE)),
            COUNT | IS_SELECTED => 0,
            _ => -1,
        };
    };
    match what {
        INDEX => model.selected_index(),
        ANCHOR => model.anchor_index(),
        COUNT => model.count() as i32,
        IS_SINGLE => i32::from(model.single_select()),
        IS_SELECTED => i32::from(model.is_selected(index)),
        _ => -1,
    }
}

/// The ranges of what is selected in a control, two numbers each: they are there until the selection changes, and `count` gets how many there
/// are. It calls nothing. UI thread only.
///
/// # Safety
/// `control` is an object of FerroUI, `count` is writable.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_selection_ranges(control: *const FerroObject, count: *mut i32) -> *const i32 {
    // SAFETY: the caller's.
    let model = control_of(unsafe { &*control }).and_then(binding::model_of);
    let (first, length) = match model.as_ref().and_then(|model| model.as_internal_selection_model()).map(binding::selected) {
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
    first.cast()
}

/// Changes the selection of a control, by the numbers above. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_selection_do(control: FerroHandle, what: i32, first: i32, last: i32) -> FerroStatus {
    let Some(control) = object_of(control).and_then(|object| object.cast::<SelectingItemsControl>()) else {
        return FERRO_BAD_HANDLE;
    };
    if !(SET_INDEX..=GIVE).contains(&what) {
        return FERRO_INVALID_ARGUMENT;
    }
    status_of(|| match what {
        BEGIN_UPDATE => binding::begin_update(&control),
        END_UPDATE => binding::end_update(&control),
        SELECT_FIRST => binding::select_first(&control),
        GIVE => control.set_selection((first != 0).then(|| ManagedModel::new(&control))),
        TAKE_SOURCE => {
            select_wanted(&control);
            binding::take_source(&control);
        }
        _ => change(&*binding::own_model(&control), what, first, last),
    })
}

fn change(model: &dyn ISelectionModel, what: i32, first: i32, last: i32) {
    match what {
        SET_INDEX => model.set_selected_index(first),
        SET_ANCHOR => model.set_anchor_index(first),
        SET_SINGLE => model.set_single_select(first != 0),
        BEGIN => model.begin_batch_update(),
        END => model.end_batch_update(),
        SELECT => model.select(first),
        DESELECT => model.deselect(first),
        SELECT_RANGE => model.select_range(first, last),
        DESELECT_RANGE => model.deselect_range(first, last),
        SELECT_ALL => model.select_all(),
        CLEAR => model.clear(),
        HOLD | WATCH => {
            if let Some(own) = model.as_internal_selection_model() {
                (if what == HOLD { binding::hold } else { binding::watch })(own, first != 0);
            }
        }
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
/// it, and behind them of those that left. UI thread only.
///
/// # Safety
/// `indexes` has `joined + left` numbers.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_selection_event(control: FerroHandle, what: i32, indexes: *const i32, joined: i32, left: i32) -> FerroStatus {
    let Some(control) = object_of(control) else {
        return FERRO_BAD_HANDLE;
    };
    let (Ok(joined), Ok(left)) = (usize::try_from(joined), usize::try_from(left)) else {
        return FERRO_INVALID_ARGUMENT;
    };
    // SAFETY: the caller's.
    let indexes = if joined + left == 0 { &[] } else { unsafe { std::slice::from_raw_parts(indexes, joined + left) } };
    let (joined, left) = (indexes[..joined].to_vec(), indexes[joined..].to_vec());
    status_of(|| {
        let Some(events) = EVENTS.with(|all| all.borrow().get(&address_of(&control)).and_then(std::rc::Weak::upgrade)) else { return };
        match what {
            CHANGED => {
                let list = |items: Vec<i32>| Some(Rc::new(ReadOnlySelectionList::new(items)) as Rc<dyn IReadOnlySelectionList<i32>>);
                let none = || Some(Rc::new(ReadOnlySelectionList::new(Vec::new())) as Rc<dyn IReadOnlySelectionList<Option<BoxedValue>>>);
                let args = SelectionModelSelectionChangedEventArgsOf::<BoxedValue>::new(list(left), list(joined), none(), none());
                for (_, handler) in events.selection_changed.snapshot().iter() {
                    handler(&args);
                }
            }
            LOST => {
                for (_, handler) in events.lost.snapshot().iter() {
                    handler();
                }
            }
            _ => {
                if let Some(name) = usize::try_from(what - PROPERTY).ok().and_then(|number| PROPERTIES.get(number)) {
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
    static EVENTS: std::cell::RefCell<crate::managed::Addresses<std::rc::Weak<ModelEvents>>> = std::cell::RefCell::default();
}

/// The model of an application a control of .NET has: .NET is asked for it. Its items are those of the control.
struct ManagedModel {
    control: WeakRef<FerroObject>,
    events: Rc<ModelEvents>,
}

/// A handler that goes with the model.
struct Kept;

impl IDisposable for Kept {
    fn dispose(&self) {}
}

impl ManagedModel {
    fn new(control: &Ref<SelectingItemsControl>) -> Rc<dyn ISelectionModel> {
        let control: Ref<FerroObject> = control.clone().upcast();
        let events = Rc::new(ModelEvents { changed: Event::new(), selection_changed: HandlerList::new(), lost: HandlerList::new() });
        EVENTS.with(|all| all.borrow_mut().insert(address_of(&control), Rc::downgrade(&events)));
        Rc::new(Self { control: control.downgrade(), events })
    }

    fn ask(&self, what: i32, first: i32, last: i32) -> i32 {
        let Some((data, calls)) = self.control.upgrade().and_then(|control| peer_data(&control)).zip(callbacks()) else { return -1 };
        // SAFETY: .NET gave the function and the data.
        unsafe { (calls.selection_call)(data, what, first, last) }
    }

    fn indexes(&self) -> Vec<i32> {
        (0..self.ask(COUNT, 0, 0)).map(|place| self.ask(SELECTED_AT, place, 0)).collect()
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
        self.ask(IS_SINGLE, 0, 0) != 0
    }

    fn set_single_select(&self, value: bool) {
        self.ask(SET_SINGLE, i32::from(value), 0);
    }

    fn selected_index(&self) -> i32 {
        self.ask(INDEX, 0, 0)
    }

    fn set_selected_index(&self, value: i32) {
        self.ask(SET_INDEX, value, 0);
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
        self.ask(ANCHOR, 0, 0)
    }

    fn set_anchor_index(&self, value: i32) {
        self.ask(SET_ANCHOR, value, 0);
    }

    fn count(&self) -> usize {
        usize::try_from(self.ask(COUNT, 0, 0)).unwrap_or(0)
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
        self.ask(BEGIN, 0, 0);
    }

    fn end_batch_update(&self) {
        self.ask(END, 0, 0);
    }

    fn is_selected(&self, index: i32) -> bool {
        self.ask(IS_SELECTED, index, 0) != 0
    }

    fn select(&self, index: i32) {
        self.ask(SELECT, index, 0);
    }

    fn deselect(&self, index: i32) {
        self.ask(DESELECT, index, 0);
    }

    fn select_range(&self, start: i32, end: i32) {
        self.ask(SELECT_RANGE, start, end);
    }

    fn deselect_range(&self, start: i32, end: i32) {
        self.ask(DESELECT_RANGE, start, end);
    }

    fn select_all(&self) {
        self.ask(SELECT_ALL, 0, 0);
    }

    fn clear(&self) {
        self.ask(CLEAR, 0, 0);
    }
}
