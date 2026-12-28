//! The box that completes what is typed, with items of .NET. FerroUI searches, opens the list and selects; .NET knows what the items
//! are, has the filters and the selectors of an application, and the list of a template of its own, an `ISelectionAdapter`.

use crate::managed::{address_of, Addresses, callbacks, items_of, new_items, owner_of, peer_data, status_of, ManagedItem};
use crate::managed_selection::place_of;
use ferroui_base::input::KeyEventArgs;
use ferroui_base::interactivity::RoutedEventArgs;
use ferroui_base::reactive::{Disposable, IDisposable};
use ferroui_base::threading::{CancellationToken, Canceled};
use ferroui_base::utilities::{CancelEventArgs, FormatError, HandlerList};
use ferroui_base::{BoxedValue, FerroObject, Ref, WeakRef};
use ferroui_capi::{object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT};
use ferroui_controls::utils::ISelectionAdapter;
use ferroui_controls::{AutoCompleteAsyncPopulator, AutoCompleteBox, AutoCompleteFilterMode, AutoCompleteFilterPredicate, AutoCompleteSelector, CalendarDatePicker, ItemsSource, SelectionChangedEventArgs};
use std::cell::RefCell;
use std::rc::Rc;

// What `search` asks or tells. Numbers: the index of an item, or what is said here.
/// Whether an item matches the text, as `TextFilter` says.
const TEXT_FILTER: i32 = 0;
/// The same for `ItemFilter`.
const ITEM_FILTER: i32 = 1;
/// The text of the box for an item that is selected, as `TextSelector` says.
const TEXT_SELECTOR: i32 = 2;
/// The same for `ItemSelector`.
const ITEM_SELECTOR: i32 = 3;
/// `AsyncPopulator` starts to look for the text.
const ASYNC_POPULATOR: i32 = 4;
/// What it looks for is not needed any more.
const CANCEL: i32 = 5;
/// The events `Populating` (whether it is cancelled) and `Populated`.
const POPULATING: i32 = 6;
const POPULATED: i32 = 7;
/// The list opens, or closes: whether it is cancelled.
const OPENING: i32 = 8;
const CLOSING: i32 = 10;
/// The items that match, by their indexes.
const VIEW: i32 = 12;
/// The place of the selected item of the list in the items that match.
const SELECTED: i32 = 13;
/// Selects the item at that place in the list.
const SELECT: i32 = 14;
/// A key and its modifiers, for the list: whether it took it.
const KEY: i32 = 15;
/// The text of a picker of dates is no date, or one that cannot be selected: what is wrong, and the text.
const NO_DATE: i32 = 16;
const OUTSIDE_DATE: i32 = 17;

ferroui_base::ferro_thread_local! {
    /// Ends the wait for the `AsyncPopulator` of a box, by the address of that.
    static WAITING: RefCell<Addresses<CancellationToken>> = RefCell::new(Addresses::default());
}

fn box_of(handle: FerroHandle) -> Option<Ref<AutoCompleteBox>> {
    object_of(handle)?.cast::<AutoCompleteBox>()
}

/// Asks the .NET object of a box, with the text that is searched for and the one of an item.
fn ask(control: &FerroObject, what: i32, search: Option<&str>, text: Option<&str>, numbers: &[i32], reply: &mut [u8]) -> i32 {
    let Some((data, calls)) = peer_data(control).zip(callbacks()) else { return 0 };
    let bytes = |text: Option<&str>| text.map_or((std::ptr::null(), -1), |text| (text.as_ptr(), text.len() as i32));
    let ((search, search_length), (text, length)) = (bytes(search), bytes(text));
    // SAFETY: .NET gave the function and the data; what it is given lives through the call, and it writes no more than there is room for.
    unsafe { (calls.search)(data, what, search, search_length, text, length, numbers.as_ptr(), numbers.len() as i32, reply.as_mut_ptr(), reply.len() as i32) }
}

fn ask_text(control: &FerroObject, what: i32, search: Option<&str>, text: Option<&str>, numbers: &[i32]) -> String {
    let mut reply = vec![0; 512];
    loop {
        let length = usize::try_from(ask(control, what, search, text, numbers, &mut reply)).unwrap_or(0);
        if length <= reply.len() {
            return String::from_utf8_lossy(&reply[..length]).into_owned();
        }
        reply.resize(length, 0);
    }
}

fn index_of(item: Option<&BoxedValue>) -> i32 {
    item.and_then(|item| item.downcast_ref::<ManagedItem>()).and_then(ManagedItem::index).unwrap_or(-1)
}

/// Tells .NET the events of a box from when it has an object of .NET.
pub(crate) fn connect(object: &Ref<FerroObject>, control: &AutoCompleteBox) {
    let weak = object.downgrade();
    let tell = move |what: i32, text: Option<&str>| weak.upgrade().is_some_and(|control| ask(&control, what, text, None, &[], &mut []) != 0);
    let cancelling = tell.clone();
    let cancelling = move |what: i32| {
        let tell = cancelling.clone();
        move |args: &CancelEventArgs| {
            if tell(what, None) {
                args.set_cancel(true);
            }
        }
    };
    let weak = object.downgrade();
    let selecting = object.downgrade();
    control
        .selection_changed(move |_, args| {
            let Some((control, calls)) = selecting.upgrade().zip(callbacks()) else { return };
            let joined = args.added_items().first().map(|item| place_of(item)).map(|place| [place, place]);
            if let Some(data) = peer_data(&control) {
                let joined = joined.as_ref();
                // SAFETY: .NET gave the function and the data; the range lives through the call.
                unsafe { (calls.selection_changed)(data, 0, joined.map_or(std::ptr::null(), |range| range.as_ptr()), i32::from(joined.is_some()), std::ptr::null(), 0, 0) };
            }
        });
    control
        .populating(move |args| {
            if tell(POPULATING, args.parameter()) {
                args.set_cancel(true);
            }
        })
        .detach();
    control
        .populated(move |args| {
            let Some(control) = weak.upgrade() else { return };
            // The list of a template of .NET knows them already.
            if !control.downcast_ref::<AutoCompleteBox>().and_then(AutoCompleteBox::selection_adapter).is_some_and(|adapter| is_managed(&adapter, &control)) {
                tell_view(&control, args.data());
            }
            ask(&control, POPULATED, None, None, &[], &mut []);
        })
        .detach();
    control.drop_down_opening(cancelling(OPENING)).detach();
    control.drop_down_closing(cancelling(CLOSING)).detach();
}

/// Tells .NET of a text that gives a picker no date, from when it has an object of .NET. What a handler wants thrown .NET throws where the text came from.
pub(crate) fn connect_picker(object: &Ref<FerroObject>, picker: &CalendarDatePicker) {
    let weak = object.downgrade();
    picker
        .date_validation_error(move |args| {
            let Some(picker) = weak.upgrade() else { return };
            let what = if args.exception().is::<FormatError>() { NO_DATE } else { OUTSIDE_DATE };
            ask(&picker, what, Some(&args.exception().to_string()), Some(args.text()), &[], &mut []);
        })
        .detach();
}

/// Whether a text matches what is searched for, as a mode of a box says it (`AutoCompleteFilterMode`, whose numbers begin with 0 for none).
///
/// # Safety
/// `search` and `text` have as many bytes of UTF-8 as they say.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_search_matches(mode: i32, search: *const u8, search_length: i64, text: *const u8, length: i64) -> bool {
    use AutoCompleteFilterMode::*;
    const MODES: [AutoCompleteFilterMode; 13] = [
        None, StartsWith, StartsWithCaseSensitive, StartsWithOrdinal, StartsWithOrdinalCaseSensitive, Contains, ContainsCaseSensitive, ContainsOrdinal,
        ContainsOrdinalCaseSensitive, Equals, EqualsCaseSensitive, EqualsOrdinal, EqualsOrdinalCaseSensitive,
    ];
    let Some(filter) = usize::try_from(mode).ok().and_then(|mode| MODES.get(mode)?.filter()) else { return true };
    // SAFETY: the caller's.
    let read = |at: *const u8, length: i64| String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(at, length as usize) });
    let (search, text) = (read(search, search_length), read(text, length).into_owned());
    filter.invoke(Some(&search), &Some(text))
}

/// Has a box use a function of .NET, by its number in `search` (0 to 4), or no longer. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_search_function(control: FerroHandle, function: i32, has: bool) -> FerroStatus {
    crate::changes::take_first!();
    let Some(control) = box_of(control) else {
        return FERRO_BAD_HANDLE;
    };
    let object: Ref<FerroObject> = control.clone().upcast();
    let weak = object.downgrade();
    let place = match function {
        TEXT_FILTER => AutoCompleteBox::text_filter_property().as_property(),
        ITEM_FILTER => AutoCompleteBox::item_filter_property().as_property(),
        TEXT_SELECTOR => AutoCompleteBox::text_selector_property().as_property(),
        ITEM_SELECTOR => AutoCompleteBox::item_selector_property().as_property(),
        _ => AutoCompleteBox::async_populator_property().as_property(),
    };
    // .NET has the function itself.
    status_of(|| crate::store::taking(&object, place, || match function {
        TEXT_FILTER => control.set_text_filter(has.then(|| {
            // It is given the text FerroUI has asked for already, as .NET asks for the one of `FormatValue`.
            AutoCompleteFilterPredicate::new(move |search, text: &Option<String>| {
                weak.upgrade().is_some_and(|control| ask(&control, TEXT_FILTER, search, text.as_deref(), &[], &mut []) != 0)
            })
        })),
        ITEM_FILTER => control.set_item_filter(has.then(|| {
            AutoCompleteFilterPredicate::new(move |search, item: &Option<BoxedValue>| {
                weak.upgrade().is_some_and(|control| ask(&control, ITEM_FILTER, search, None, &[index_of(item.as_ref())], &mut []) != 0)
            })
        })),
        TEXT_SELECTOR => control.set_text_selector(has.then(|| {
            AutoCompleteSelector::new(move |search, text: &Option<String>| {
                weak.upgrade().map(|control| ask_text(&control, TEXT_SELECTOR, search, text.as_deref(), &[])).unwrap_or_default()
            })
        })),
        ITEM_SELECTOR => control.set_item_selector(has.then(|| {
            AutoCompleteSelector::new(move |search, item: &BoxedValue| {
                weak.upgrade().map(|control| ask_text(&control, ITEM_SELECTOR, search, None, &[index_of(Some(item))])).unwrap_or_default()
            })
        })),
        _ => control.set_async_populator(has.then(|| {
            AutoCompleteAsyncPopulator::new(move |search, token| {
                let finished = CancellationToken::new();
                if let Some(control) = weak.upgrade() {
                    crate::records::hold(&control);
                    WAITING.with(|waiting| waiting.borrow_mut().insert(address_of(&control), finished.clone()));
                    let (weak, ended) = (weak.clone(), finished.clone());
                    token
                        .register_local(move || {
                            ended.cancel();
                            if let Some(control) = weak.upgrade() {
                                ask(&control, CANCEL, None, None, &[], &mut []);
                            }
                        })
                        .detach();
                    ask(&control, ASYNC_POPULATOR, search.as_deref(), None, &[], &mut []);
                } else {
                    finished.cancel();
                }
                // .NET gives the box the items it found, and completes it.
                Box::pin(async move {
                    finished.cancelled().await;
                    Err(Canceled)
                })
            })
        })),
    }))
}

/// The `AsyncPopulator` of a box has found what it looked for, or failed. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_search_populated(control: FerroHandle) -> FerroStatus {
    let Some(control) = object_of(control) else {
        return FERRO_BAD_HANDLE;
    };
    let waiting = WAITING.with(|waiting| waiting.borrow_mut().remove(&address_of(&control)));
    status_of(|| {
        if let Some(finished) = waiting {
            finished.cancel();
        }
    })
}

/// Selects the item at `index` of a box, none for -1, or for -2 one that is not among the items, whose text is that of the index -1. UI thread
/// only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_search_select(control: FerroHandle, index: i32) -> FerroStatus {
    crate::changes::take_first!();
    let Some(control) = box_of(control) else {
        return FERRO_BAD_HANDLE;
    };
    status_of(|| {
        let owner: &FerroObject = ferroui_base::Upcast::upcast(&*control);
        let item = match usize::try_from(index) {
            Ok(index) => items_of(address_of(owner)).and_then(|items| items.snapshot().get(index).cloned()),
            Err(_) if index == -2 => new_items(owner_of(owner), 1).pop(),
            Err(_) => None,
        };
        control.set_selected_item(item.map(|item| Rc::new(item) as BoxedValue));
    })
}

fn tell_view(control: &FerroObject, view: &ItemsSource) {
    let indexes: Vec<i32> = view.to_vec().iter().map(place_of).collect();
    ask(control, VIEW, None, None, &indexes, &mut []);
}

/// The list of a template of .NET.
struct ManagedAdapter {
    control: WeakRef<FerroObject>,
    /// What the list shows, and the number of its handler.
    source: RefCell<Option<(ItemsSource, Option<u64>)>>,
    selection_changed: HandlerList<dyn Fn(&SelectionChangedEventArgs)>,
    commit: HandlerList<dyn Fn(&RoutedEventArgs)>,
    cancel: HandlerList<dyn Fn(&RoutedEventArgs)>,
}

ferroui_base::ferro_thread_local! {
    /// The lists of .NET, by the addresses of their boxes.
    static ADAPTERS: RefCell<Addresses<std::rc::Weak<ManagedAdapter>>> = RefCell::new(Addresses::default());
}

fn adapter_of(control: &FerroObject) -> Option<Rc<ManagedAdapter>> {
    ADAPTERS.with(|all| all.borrow().get(&address_of(control)).and_then(std::rc::Weak::upgrade))
}

fn is_managed(adapter: &Rc<dyn ISelectionAdapter>, control: &FerroObject) -> bool {
    adapter_of(control).is_some_and(|known| std::ptr::addr_eq(Rc::as_ptr(&known), Rc::as_ptr(adapter)))
}

impl ManagedAdapter {
    fn ask(&self, what: i32, numbers: &[i32]) -> i32 {
        self.control.upgrade().map_or(-1, |control| ask(&control, what, None, None, numbers, &mut []))
    }

    fn handled<F: ?Sized + 'static>(&self, list: fn(&Self) -> &HandlerList<F>, handler: Rc<F>) -> Rc<dyn IDisposable> {
        let token = list(self).add(handler);
        let control = self.control.clone();
        Disposable::create(move || {
            if let Some(this) = control.upgrade().and_then(|control| adapter_of(&control)) {
                list(&this).remove(token);
            }
        })
    }
}

impl ISelectionAdapter for ManagedAdapter {
    fn selected_item(&self) -> Option<BoxedValue> {
        let index = usize::try_from(self.ask(SELECTED, &[])).ok()?;
        let source = self.source.borrow();
        let list = source.as_ref()?.0.list();
        if index < list.count() { list.get_at(index) } else { None }
    }

    fn set_selected_item(&self, value: Option<BoxedValue>) {
        let source = self.source.borrow().as_ref().map(|source| source.0.clone());
        self.ask(SELECT, &[value.and_then(|value| Some(source?.list().index_of(&Some(value)))).unwrap_or(-1)]);
    }

    fn selection_changed(&self, handler: Rc<dyn Fn(&SelectionChangedEventArgs)>) -> Rc<dyn IDisposable> {
        self.handled(|this| &this.selection_changed, handler)
    }

    fn items_source(&self) -> Option<ItemsSource> {
        self.source.borrow().as_ref().map(|source| source.0.clone())
    }

    fn set_items_source(&self, value: Option<ItemsSource>) {
        if let Some((source, Some(token))) = self.source.take() {
            source.list().remove_collection_changed(token);
        }
        let Some(source) = value else { return };
        let weak = self.control.clone();
        let shown = source.clone();
        let token = source.list().add_collection_changed(Rc::new(move |_| {
            if let Some(control) = weak.upgrade() {
                tell_view(&control, &shown);
            }
        }));
        *self.source.borrow_mut() = Some((source.clone(), token));
        if let Some(control) = self.control.upgrade() {
            tell_view(&control, &source);
        }
    }

    fn commit(&self, handler: Rc<dyn Fn(&RoutedEventArgs)>) -> Rc<dyn IDisposable> {
        self.handled(|this| &this.commit, handler)
    }

    fn cancel(&self, handler: Rc<dyn Fn(&RoutedEventArgs)>) -> Rc<dyn IDisposable> {
        self.handled(|this| &this.cancel, handler)
    }

    fn handle_key_down(&self, e: &KeyEventArgs) {
        if self.ask(KEY, &[e.key as i32, e.key_modifiers.bits() as i32]) > 0 {
            e.set_handled(true);
        }
    }
}

/// Gives a box the list of a template of .NET, or takes it away. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_search_list(control: FerroHandle, has: bool) -> FerroStatus {
    crate::changes::take_first!();
    let Some(control) = box_of(control) else {
        return FERRO_BAD_HANDLE;
    };
    let object: Ref<FerroObject> = control.clone().upcast();
    status_of(|| {
        let adapter = has.then(|| {
            Rc::new(ManagedAdapter {
                control: object.downgrade(),
                source: RefCell::new(None),
                selection_changed: HandlerList::new(),
                commit: HandlerList::new(),
                cancel: HandlerList::new(),
            })
        });
        // The one from before ends first, while its handlers are still found.
        control.set_selection_adapter(None);
        crate::records::hold(&object);
        ADAPTERS.with(|all| match &adapter {
            Some(adapter) => drop(all.borrow_mut().insert(address_of(&object), Rc::downgrade(adapter))),
            None => drop(all.borrow_mut().remove(&address_of(&object))),
        });
        control.set_selection_adapter(adapter.map(|adapter| adapter as Rc<dyn ISelectionAdapter>));
    })
}

/// Tells a box what happened in its list of .NET: 0, another item is selected; 1, it is taken; 2, the selection is given up. UI thread
/// only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_search_list_event(control: FerroHandle, event: i32) -> FerroStatus {
    crate::changes::take_first!();
    let Some(adapter) = object_of(control).and_then(|control| adapter_of(&control)) else {
        return FERRO_BAD_HANDLE;
    };
    let plain = |list: &HandlerList<dyn Fn(&RoutedEventArgs)>| {
        for (_, handler) in list.snapshot().iter() {
            handler(&RoutedEventArgs::new());
        }
    };
    match event {
        0 => status_of(|| {
            let args = SelectionChangedEventArgs::new::<SelectionChangedEventArgs>(None, Vec::new(), Vec::new());
            for (_, handler) in adapter.selection_changed.snapshot().iter() {
                handler(&args);
            }
        }),
        1 => status_of(|| plain(&adapter.commit)),
        2 => status_of(|| plain(&adapter.cancel)),
        _ => FERRO_INVALID_ARGUMENT,
    }
}

/// What .NET knew of a box is gone with its object.
pub(crate) fn forget(address: usize) {
    let waiting = WAITING.with(|waiting| waiting.borrow_mut().remove(&address));
    ADAPTERS.with(|all| all.borrow_mut().remove(&address));
    if let Some(finished) = waiting {
        finished.cancel();
    }
}
