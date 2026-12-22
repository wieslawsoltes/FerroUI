//! The selection of .NET is the one of FerroUI: the model of an items control, or one an application makes
//! itself. What an item is, .NET knows by its index. It is told the items that join and leave the selection by
//! their indexes; one that leaves the items with the same change has the index `-1 - n`, where `n` is its place
//! among those that leave.

use crate::managed::{Addresses, callbacks, change_items, forget_items, items_of, leaving_items, new_items, status_of, ManagedItem};
use crate::managed_input::data_of;
use ferroui_base::collections::FerroList;
use ferroui_base::interactivity::{IRoutedEventArgs, Interactive, RoutedEvent, RoutingStrategies};
use ferroui_base::reactive::IDisposable;
use ferroui_base::{BoxedValue, FerroObject, Ref, TypeInfo, Upcast};
use ferroui_capi::{known_handle, object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_NULL_POINTER};
use ferroui_capi_base::opaque;
use ferroui_controls::primitives::SelectingItemsControl;
use ferroui_controls::selection::{ISelectionModel, SelectionModel};
use ferroui_controls::{AutoCompleteBox, ItemsSource, SelectionChangedEventArgs, TreeView};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::rc::Rc;

ferroui_base::ferro_thread_local! {
    static LISTENING: Cell<bool> = const { Cell::new(false) };
    static LISTENING_TO_BOX: Cell<bool> = const { Cell::new(false) };
    /// What .NET hears of a model ends with its object there, by the address of that.
    static WATCHED: RefCell<Addresses<Vec<Rc<dyn IDisposable>>>> = RefCell::new(Addresses::default());
}

/// No item .NET has.
const UNKNOWN: i32 = i32::MIN;

/// Tells .NET the selections of its controls from now on.
pub(crate) fn listen(object: &FerroObject) {
    if !(object.is::<SelectingItemsControl>() || object.is::<TreeView>()) || LISTENING.with(|listening| listening.replace(true)) {
        return;
    }
    listen_to(SelectingItemsControl::TYPE, SelectingItemsControl::selection_changed_event(), report);
    listen_to(TreeView::TYPE, SelectingItemsControl::selection_changed_event(), report_tree);
}

/// Tells .NET the selections of a box that completes what is typed from now on.
pub(crate) fn listen_to_box() {
    if LISTENING_TO_BOX.with(|listening| listening.replace(true)) {
        return;
    }
    listen_to(AutoCompleteBox::TYPE, AutoCompleteBox::selection_changed_event(), report);
}

fn listen_to(class: &'static TypeInfo, event: &RoutedEvent<SelectionChangedEventArgs>, report: fn(&FerroObject, &SelectionChangedEventArgs)) {
    event
        .add_class_handler_untyped(
            class,
            move |target: &Interactive, args: &dyn IRoutedEventArgs| {
                let object: &FerroObject = target.upcast();
                if known_handle(object).is_some() && args.as_routed_event_args().is_source(object) {
                    if let Some(changed) = args.downcast_ref::<SelectionChangedEventArgs>() {
                        report(object, changed);
                    }
                }
            },
            RoutingStrategies::DIRECT.union(RoutingStrategies::BUBBLE),
            true,
        )
        .detach();
}

/// The indexes of items of the control or the model at `owner`, as a change of its selection tells them. `likely` has indexes of items that
/// are selected: the numbers of items that came together go up with their indexes, so one known place gives those around it.
pub(crate) fn indexes_of(owner: usize, items: &[Option<BoxedValue>], likely: &[i32], out: &mut Vec<i32>) {
    if items.is_empty() {
        return;
    }
    let (known, leaving) = (items_of(owner).map(|known| known.snapshot()), leaving_items(owner));
    let known = known.as_ref().map_or(&[][..], |known| &known[..]);
    let id_at = |at: i64| usize::try_from(at).ok().and_then(|at| known.get(at)).map(ManagedItem::id);
    let mut shifts: Vec<i64> = likely.iter().filter_map(|at| Some(i64::from(*at) - id_at(i64::from(*at))?)).collect();
    shifts.extend([0, known.len() as i64 - 1].into_iter().filter_map(|at| Some(at - id_at(at)?)));
    // Made for what is at no likely place: the places of all items.
    let mut all: Option<HashMap<i64, i32>> = None;
    for item in items {
        let Some(id) = item.as_ref().and_then(|item| item.downcast_ref::<ManagedItem>()).map(ManagedItem::id) else {
            out.push(UNKNOWN);
            continue;
        };
        let gone = || leaving.as_ref().and_then(|leaving| leaving.iter().position(|item| item.id() == id)).map(|at| -1 - at as i32);
        let near = shifts.iter().map(|shift| id + shift).find(|at| id_at(*at) == Some(id)).map(|at| at as i32);
        let index = near.or_else(gone).or_else(|| {
            let all = all.get_or_insert_with(|| known.iter().zip(0..).map(|(item, at)| (item.id(), at)).collect());
            let at = all.get(&id).copied()?;
            shifts.push(i64::from(at) - id);
            Some(at)
        });
        out.push(index.unwrap_or(UNKNOWN));
    }
}

/// Places where items of a change are likely: the selected one, the anchor and the ends of the selection.
fn likely_of(model: &Rc<dyn ISelectionModel>) -> [i32; 4] {
    let selected = model.selected_indexes();
    let end = |at: usize| if at < selected.count() { selected.get(at) } else { -1 };
    [model.selected_index(), model.anchor_index(), end(0), end(selected.count().saturating_sub(1))]
}

/// The selection of an items control changed.
fn report(object: &FerroObject, args: &SelectionChangedEventArgs) {
    let data = data_of(object);
    let Some(calls) = callbacks().filter(|_| !data.is_null()) else {
        return;
    };
    let owner = object as *const FerroObject as usize;
    let mut indexes = Vec::new();
    let control = object.downcast_ref::<SelectingItemsControl>();
    let likely = control.map_or([-1; 4], |control| likely_of(&control.selection()));
    indexes_of(owner, args.added_items(), &likely, &mut indexes);
    let added = indexes.len();
    indexes_of(owner, args.removed_items(), &likely, &mut indexes);
    // SAFETY: .NET gave the function and the data; the indexes live through the call.
    unsafe { (calls.selection_changed)(data, indexes.as_ptr(), added as i32, (indexes.len() - added) as i32, control.map_or(-1, |control| control.selected_index())) };
}

/// The selection of a tree changed: each item has the number of its control among those .NET is told first.
fn report_tree(object: &FerroObject, args: &SelectionChangedEventArgs) {
    let data = data_of(object);
    let Some(calls) = callbacks().filter(|_| !data.is_null()) else {
        return;
    };
    let mut owners: Vec<*mut c_void> = Vec::new();
    let mut places = Vec::new();
    for item in args.added_items().iter().chain(args.removed_items()) {
        let Some(token) = item.as_ref().and_then(|item| item.downcast_ref::<ManagedItem>()) else {
            places.extend([0, UNKNOWN]);
            continue;
        };
        let owner = token.owner_data();
        let number = owners.iter().position(|known| *known == owner).unwrap_or_else(|| {
            owners.push(owner);
            owners.len() - 1
        });
        places.push(number as i32);
        indexes_of(token.owner(), std::slice::from_ref(item), &[], &mut places);
    }
    let added = args.added_items().len();
    // SAFETY: as above.
    unsafe { (calls.tree_selection_changed)(data, owners.as_ptr().cast(), owners.len() as i32, places.as_ptr(), added as i32, (places.len() / 2 - added) as i32) };
}

/// The names of the properties of a model, by the number .NET is told.
const NAMES: [&str; 10] = [
    "SelectedIndex", "SelectedIndexes", "SelectedItem", "SelectedItems", "AnchorIndex", "Count", "SingleSelect", "Source", "WritableSelectedItems", "Ranges",
];

/// `event`: a property changed, whose number is the first of the values.
const PROPERTY: i32 = 0;
/// The indexes from the first value on changed by the second one.
const INDEXES: i32 = 1;
/// Nothing is selected any more.
const LOST: i32 = 2;
/// The items are others.
const RESET: i32 = 3;
/// The selection changed: the numbers of ranges that joined it, of ranges that left it and of items that left both, and these.
const SELECTION: i32 = 4;

/// What .NET hears of a model, with the values of the event.
type ModelEvent = unsafe extern "C" fn(owner: *mut c_void, what: i32, values: *const i32, count: i32);

/// The indexes as pairs: the first and the last of each range.
fn push_ranges(indexes: impl Iterator<Item = i32>, ranges: &mut Vec<i32>) -> i32 {
    let first = ranges.len();
    for index in indexes {
        match ranges[first..].last_mut() {
            Some(last) if *last + 1 == index => *last = index,
            _ => ranges.extend([index, index]),
        }
    }
    ((ranges.len() - first) / 2) as i32
}

fn address_of_model(model: &Rc<dyn ISelectionModel>) -> usize {
    Rc::as_ptr(model).cast::<()>() as usize
}

/// Tells .NET what happens to a model, until [`ferro_avalonia_model_forget`].
fn watch(model: &Rc<dyn ISelectionModel>, owner: usize, data: *mut c_void, event: ModelEvent) {
    let tell = move |kind: i32, values: &[i32]| {
        // SAFETY: .NET gave the function and the data, and forgets the model before they end; the values live through the call.
        unsafe { event(data, kind, values.as_ptr(), values.len() as i32) };
    };
    let changed = Rc::downgrade(model);
    let token = model.property_changed().add(Rc::new(move |name: &str| {
        if let Some(number) = NAMES.iter().position(|known| *known == name) {
            tell(PROPERTY, &[number as i32]);
        }
    }));
    let subscriptions: Vec<Rc<dyn IDisposable>> = vec![
        Rc::new(Ending(Cell::new(Some(Box::new(move || {
            if let Some(model) = changed.upgrade() {
                model.property_changed().remove(token);
            }
        }))))),
        model.indexes_changed(Rc::new(move |e| tell(INDEXES, &[e.start_index(), e.delta()]))),
        model.lost_selection(Rc::new(move || tell(LOST, &[]))),
        model.source_reset(Rc::new(move || tell(RESET, &[]))),
        model.selection_changed(Rc::new(move |e| {
            let mut values = vec![0; 3];
            let joined = push_ranges(e.selected_indexes().iter(), &mut values);
            let left = push_ranges(e.deselected_indexes().iter(), &mut values);
            (values[0], values[1]) = (joined, left);
            // What left with its item has no index any more.
            if e.deselected_indexes().is_empty() {
                let first = values.len();
                indexes_of(owner, &e.deselected_items().to_vec(), &[], &mut values);
                values[2] = (values.len() - first) as i32;
            }
            tell(SELECTION, &values);
        })),
    ];
    WATCHED.with(|watched| watched.borrow_mut().entry(data as usize).or_default().extend(subscriptions));
}

/// Ends something once.
struct Ending(Cell<Option<Box<dyn FnOnce()>>>);

impl IDisposable for Ending {
    fn dispose(&self) {
        if let Some(end) = self.0.take() {
            end();
        }
    }
}

/// Makes a model of its own for an object of .NET, `data`, which hears of it through `event`. A handle .NET releases with
/// `ferro_opaque_release`. UI thread only.
///
/// # Safety
/// `model` is writable; `event` may be called with `data` until [`ferro_avalonia_model_forget`].
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_model_new(data: *mut c_void, event: ModelEvent, model: *mut FerroHandle) -> FerroStatus {
    if model.is_null() {
        return FERRO_NULL_POINTER;
    }
    status_of(|| {
        let made: Rc<dyn ISelectionModel> = SelectionModel::<BoxedValue>::new();
        watch(&made, address_of_model(&made), data, event);
        // SAFETY: the caller's.
        unsafe { model.write(opaque::insert_rc_dyn::<dyn ISelectionModel>(made)) };
    })
}

/// The model of a control, for an object of .NET as in [`ferro_avalonia_model_new`]. UI thread only.
///
/// # Safety
/// As for [`ferro_avalonia_model_new`].
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_model_of(control: FerroHandle, data: *mut c_void, event: ModelEvent, model: *mut FerroHandle) -> FerroStatus {
    let Some(control) = control_of(control) else {
        return FERRO_BAD_HANDLE;
    };
    if model.is_null() {
        return FERRO_NULL_POINTER;
    }
    status_of(|| {
        let made = control.selection();
        let owner: Ref<FerroObject> = control.upcast();
        watch(&made, &*owner as *const FerroObject as usize, data, event);
        // SAFETY: the caller's.
        unsafe { model.write(opaque::insert_rc_dyn::<dyn ISelectionModel>(made)) };
    })
}

/// Begins or ends a group of changes of a control: what is to be selected is decided at the end, as for the initialization of a control
/// of FerroUI. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_selecting_update(control: FerroHandle, begins: bool) -> FerroStatus {
    let Some(control) = control_of(control) else {
        return FERRO_BAD_HANDLE;
    };
    status_of(|| if begins { control.begin_init() } else { control.end_init() })
}

/// Selects the item at `index` as the one a control was told, or none for -1. In a box that completes what is typed, -2 is an item that
/// is not among those it has. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_select_item(control: FerroHandle, index: i32) -> FerroStatus {
    let Some(owner) = object_of(control) else {
        return FERRO_BAD_HANDLE;
    };
    let items = items_of(&*owner as *const FerroObject as usize).map(|items| items.snapshot());
    let item = usize::try_from(index).ok().and_then(|index| items?.get(index).cloned());
    if let Some(control) = owner.downcast_ref::<AutoCompleteBox>() {
        return status_of(|| crate::managed_search::select(control, item, index));
    }
    let Some(control) = owner.cast::<SelectingItemsControl>() else { return FERRO_BAD_HANDLE };
    status_of(|| control.set_selected_item(item.map(|item| Rc::new(item) as BoxedValue)))
}

/// Selects the items of a control that are marked as selected, where nothing is: for items .NET adds itself, which have no
/// containers before they are shown. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_select_marked(control: FerroHandle) -> FerroStatus {
    let Some(control) = control_of(control) else {
        return FERRO_BAD_HANDLE;
    };
    status_of(|| control.select_items_marked_as_selected())
}

/// Ends what an object of .NET hears of its model. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_model_forget(data: *mut c_void) {
    let subscriptions = WATCHED.with(|watched| watched.borrow_mut().remove(&(data as usize)));
    for subscription in subscriptions.into_iter().flatten() {
        subscription.dispose();
    }
}

fn model_of(model: FerroHandle) -> Option<Rc<dyn ISelectionModel>> {
    opaque::get_rc_dyn::<dyn ISelectionModel>(model).ok()
}

/// Gives a model of an application its items: how many there are, or -1 for none. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_model_source(model: FerroHandle, count: i32) -> FerroStatus {
    let Some(model) = model_of(model) else {
        return FERRO_BAD_HANDLE;
    };
    let owner = address_of_model(&model);
    status_of(|| {
        let before = items_of(owner);
        let items = usize::try_from(count).ok().map(|count| Rc::new(FerroList::from_items(new_items(owner, count))));
        change_items(owner, items.clone(), before, || model.set_source(items.map(ItemsSource::from)));
    })
}

/// Tells a model of an application how its items changed, as [`ferro_avalonia_items_changed`](crate::managed::ferro_avalonia_items_changed).
/// UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_model_items(model: FerroHandle, change: i32, index: i32, count: i32, target: i32) -> FerroStatus {
    let Some(model) = model_of(model) else {
        return FERRO_BAD_HANDLE;
    };
    crate::managed::apply_change(address_of_model(&model), change, index, count, target)
}

/// The ranges of the selected indexes of a model, pairs of a first and a last one: how many numbers, which are written where there is
/// room for them. UI thread only.
///
/// # Safety
/// `ranges` has room for `capacity` numbers.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_model_ranges(model: FerroHandle, ranges: *mut i32, capacity: i32) -> i32 {
    let Some(model) = model_of(model) else {
        return 0;
    };
    let mut found = Vec::new();
    push_ranges(model.selected_indexes().iter(), &mut found);
    let count = found.len() as i32;
    if count <= capacity && !ranges.is_null() {
        // SAFETY: the caller's.
        unsafe { std::ptr::copy_nonoverlapping(found.as_ptr(), ranges, found.len()) };
    }
    count
}

fn control_of(handle: FerroHandle) -> Option<Ref<SelectingItemsControl>> {
    object_of(handle)?.cast::<SelectingItemsControl>()
}

/// Gives a control the model of an application, with what is selected in it: its items are now those of the control. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_model_give(control: FerroHandle, model: FerroHandle) -> FerroStatus {
    let (Some(control), Some(model)) = (control_of(control), model_of(model)) else {
        return FERRO_BAD_HANDLE;
    };
    status_of(|| {
        let owner = address_of_model(&model);
        let has_own = items_of(owner).is_some();
        let (mut ranges, selected, anchor) = (Vec::new(), model.selected_index(), model.anchor_index());
        if has_own {
            push_ranges(model.selected_indexes().iter(), &mut ranges);
            model.set_source(None);
            forget_items(owner);
        }
        control.set_selection(Some(model.clone()));
        if !ranges.is_empty() {
            select_ranges(&model, &ranges, selected);
            model.set_anchor_index(anchor);
        }
    })
}

/// Gives a model the selection of another one: ranges of indexes, the selected index and the anchor. Nothing happens where it has
/// them. UI thread only.
///
/// # Safety
/// `ranges` has `count` numbers, two for each range.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_model_set(model: FerroHandle, ranges: *const i32, count: i32, selected_index: i32, anchor: i32) -> FerroStatus {
    let Some(model) = model_of(model) else {
        return FERRO_BAD_HANDLE;
    };
    let length = usize::try_from(count).unwrap_or(0);
    // SAFETY: the caller's.
    let ranges = if length == 0 { &[] } else { unsafe { std::slice::from_raw_parts(ranges, length) } };
    status_of(|| {
        let mut known = Vec::new();
        push_ranges(model.selected_indexes().iter(), &mut known);
        if known != ranges || model.selected_index() != selected_index {
            select_ranges(&model, ranges, selected_index);
        }
        if model.anchor_index() != anchor {
            model.set_anchor_index(anchor);
        }
    })
}

fn select_ranges(model: &Rc<dyn ISelectionModel>, ranges: &[i32], selected_index: i32) {
    model.begin_batch_update();
    model.clear();
    if selected_index >= 0 {
        model.select(selected_index);
    }
    for pair in ranges.chunks_exact(2) {
        if pair[0] != pair[1] || pair[0] != selected_index {
            model.select_range(pair[0], pair[1]);
        }
    }
    model.end_batch_update();
}
