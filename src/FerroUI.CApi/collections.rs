//! Collections, items sources and commands (#2071, docs/c-abi.md, section 22): items controls fed
//! from C without a control per item.
//!
//! **Lists.** A list ([`ferro_list_new`]) is the framework's observable list (`FerroList`) of
//! integer keys, or of texts. The caller changes it with the calls of this module (insert, remove,
//! replace, move, reset), and each change notifies the items controls that show the list, which
//! update only what changed. A key is the caller's own: the index of a row in its model, an ID; it
//! is what a template is given ([`ferro_items_set_template`]). A list of texts shows its texts
//! without a template.
//!
//! **Templates** are virtualization-friendly: an items control asks for a control only for the
//! items it shows, and a recycled control is given back to the template with the key of its new
//! item, so a list of a million keys costs eight bytes per key and a control per visible row. A
//! template with a children callback is a tree template: each item of a tree view gets the list of
//! its children when it is shown.
//!
//! **Selection** reads and changes the selection of a selecting items control by index.
//!
//! **Commands** ([`ferro_command_new`]) are `ICommand`s whose execute and can-execute are C
//! callbacks, attached to the `Command` property of a button or a menu item.
//!
//! UI thread only. Nothing here is linked into an application that does not call it.

use crate::error::{guard, status, status_or_value, Error, Result};
use crate::ids::{self, Property};
use crate::{handles, thread};
use crate::{
    FerroHandle, FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_NOT_FOUND, FERRO_NULL_POINTER, FERRO_TYPE_MISMATCH,
};
use ferroui_base::collections::FerroList;
use ferroui_base::input::ICommand;
use ferroui_base::reactive::{Disposable, IDisposable};
use ferroui_base::{AnyValue, BoxedValue, FerroObject, FerroProperty, Ref, Upcast};
use ferroui_controls::primitives::SelectingItemsControl;
use ferroui_controls::templates::{IDataTemplate, IRecyclingDataTemplate, ITemplateWithParam, ITreeDataTemplate};
use ferroui_controls::{Control, ItemsControl, ItemsSource};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_char;
use std::rc::Rc;

/// [`ferro_list_new`]: a list of integer keys.
pub const FERRO_LIST_KEYS: i64 = 0;
/// [`ferro_list_new`]: a list of texts.
pub const FERRO_LIST_TEXT: i64 = 1;

/// The callback of a template ([`ferro_items_set_template`]): returns the control for the item
/// `key` with one reference (the template takes it over), or `0` for none. `existing` is `0` to
/// make a new control, or a control this template made before, given back for another item (its
/// handle is borrowed for the call): the callback updates it for `key` and returns it, or returns a
/// new control.
pub type FerroTemplateFn = Option<unsafe extern "C" fn(token: i64, key: i64, existing: FerroHandle) -> FerroHandle>;

/// The children callback of a tree template ([`ferro_items_set_template`]): the list of the
/// children of the item `key` ([`ferro_list_new`]; the item holds a reference of its own, and the
/// caller keeps its ID), or `0` for an item without children.
pub type FerroChildrenFn = Option<unsafe extern "C" fn(token: i64, key: i64) -> i64>;

/// The callback of a command ([`ferro_command_new`]): called on the UI thread with the token of the
/// command and its parameter (the `CommandParameter` of the control when it is an integer, else
/// `0`). For can-execute a result other than `0` means the command can run; for execute the result
/// is ignored.
pub type FerroCommandFn = Option<unsafe extern "C" fn(token: i64, parameter: i64) -> i64>;

// ---- lists -------------------------------------------------------------------------------------

#[derive(Clone)]
enum KeysOrTexts {
    Keys(FerroList<i64>),
    Texts(FerroList<String>),
}

impl KeysOrTexts {
    fn items_source(&self) -> ItemsSource {
        match self {
            KeysOrTexts::Keys(list) => ItemsSource::from(Rc::new(list.clone())),
            KeysOrTexts::Texts(list) => ItemsSource::from(Rc::new(list.clone())),
        }
    }

    fn count(&self) -> usize {
        match self {
            KeysOrTexts::Keys(list) => list.count(),
            KeysOrTexts::Texts(list) => list.count(),
        }
    }
}

#[derive(Default)]
struct Lists {
    next: i64,
    map: HashMap<i64, KeysOrTexts>,
    /// The text the last `ferro_list_text` returned, with its NUL.
    text: Vec<u8>,
}

ferroui_base::ferro_thread_local! {
    static LISTS: RefCell<Lists> = RefCell::new(Lists::default());
}

/// The list `id`, cloned out of the table (a handle to the same list): changing it notifies
/// controls, which must not run with the table borrowed.
fn list(id: i64) -> Result<KeysOrTexts> {
    thread::check()?;
    LISTS
        .with_borrow(|lists| lists.map.get(&id).cloned())
        .ok_or_else(|| Error::new(FERRO_NOT_FOUND, format!("{id} is not a list (released, or never made)")))
}

fn keys(id: i64) -> Result<FerroList<i64>> {
    match list(id)? {
        KeysOrTexts::Keys(list) => Ok(list),
        KeysOrTexts::Texts(_) => Err(Error::new(FERRO_TYPE_MISMATCH, "the list holds texts, not keys")),
    }
}

fn texts(id: i64) -> Result<FerroList<String>> {
    match list(id)? {
        KeysOrTexts::Texts(list) => Ok(list),
        KeysOrTexts::Keys(_) => Err(Error::new(FERRO_TYPE_MISMATCH, "the list holds keys, not texts")),
    }
}

/// `index` as a position of a list of `count` items; `end` allows the position after the last.
fn position(index: i64, count: usize, end: bool) -> Result<usize> {
    usize::try_from(index).ok().filter(|index| *index < count || (end && *index == count)).ok_or_else(|| {
        Error::new(FERRO_INVALID_ARGUMENT, format!("{index} is not a position of a list of {count} items"))
    })
}

/// `count` keys at `keys`.
unsafe fn key_slice<'a>(keys: *const i64, count: i64) -> Result<&'a [i64]> {
    let count = usize::try_from(count).map_err(|_| Error::new(FERRO_INVALID_ARGUMENT, "the count is negative"))?;
    if count == 0 {
        return Ok(&[]);
    }
    if keys.is_null() {
        return Err(Error::new(FERRO_NULL_POINTER, "the keys are NULL"));
    }
    // SAFETY: the caller passes `count` readable keys.
    Ok(unsafe { std::slice::from_raw_parts(keys, count) })
}

/// Makes an empty list of keys ([`FERRO_LIST_KEYS`]) or of texts ([`FERRO_LIST_TEXT`]) and returns
/// its positive ID, or a negative status. [`ferro_list_release`] gives the ID back; the controls
/// that show the list keep it alive. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_list_new(kind: i64) -> i64 {
    status_or_value(|| {
        thread::check()?;
        let list = match kind {
            FERRO_LIST_KEYS => KeysOrTexts::Keys(FerroList::new()),
            FERRO_LIST_TEXT => KeysOrTexts::Texts(FerroList::new()),
            _ => return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{kind} is not a kind of list"))),
        };
        Ok(LISTS.with_borrow_mut(|lists| {
            lists.next += 1;
            let id = lists.next;
            lists.map.insert(id, list);
            id
        }))
    })
}

/// Releases the ID `list`; the controls that show the list keep showing it. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_list_release(list: i64) -> FerroStatus {
    status(|| {
        thread::check()?;
        let removed = LISTS.with_borrow_mut(|lists| lists.map.remove(&list));
        // Dropped with no borrow held: the last handle of a list drops what it holds.
        drop(removed.ok_or_else(|| Error::new(FERRO_NOT_FOUND, format!("{list} is not a list")))?);
        Ok(())
    })
}

/// The number of items of `list`, or a negative status. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_list_count(list: i64) -> i64 {
    status_or_value(|| Ok(self::list(list)?.count() as i64))
}

/// The key of the item `index` of the list of keys `list`; `0` on a failure, which is recorded. UI
/// thread only.
#[no_mangle]
pub extern "C" fn ferro_list_key(list: i64, index: i64) -> i64 {
    guard(0, || {
        let read = keys(list).and_then(|list| Ok(list.get(position(index, list.count(), false)?)));
        read.unwrap_or_else(|error| {
            error.record();
            0
        })
    })
}

/// The text of the item `index` of the list of texts `list`, NUL-terminated and owned by the
/// library until the next `ferro_list_text` on the thread. Never `NULL`: an empty string on a
/// failure, which is recorded. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_list_text(list: i64, index: i64) -> *const c_char {
    static EMPTY: &[u8] = b"\0";
    guard(EMPTY.as_ptr().cast(), || {
        let read = texts(list).and_then(|list| Ok(list.get(position(index, list.count(), false)?)));
        match read {
            Ok(text) => LISTS.with_borrow_mut(|lists| {
                lists.text.clear();
                lists.text.extend_from_slice(text.split('\0').next().unwrap_or_default().as_bytes());
                lists.text.push(0);
                lists.text.as_ptr().cast()
            }),
            Err(error) => {
                error.record();
                EMPTY.as_ptr().cast()
            }
        }
    })
}

/// Inserts `count` keys at `keys` into the list of keys `list` at `index` (`0` to its count): one
/// insert notification. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_list_insert(list: i64, index: i64, keys: *const i64, count: i64) -> FerroStatus {
    status(|| {
        // SAFETY: the caller passes `count` readable keys.
        let inserted = unsafe { key_slice(keys, count) }?;
        let list = self::keys(list)?;
        let index = position(index, list.count(), true)?;
        if !inserted.is_empty() {
            list.insert_range(index, inserted.iter().copied());
        }
        Ok(())
    })
}

/// Inserts one key into the list of keys `list` at `index`: [`ferro_list_insert`] for a language that
/// cannot pass an array (Osprey). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_list_insert_key(list: i64, index: i64, key: i64) -> FerroStatus {
    status(|| {
        let list = keys(list)?;
        list.insert(position(index, list.count(), true)?, key);
        Ok(())
    })
}

/// Inserts a text (UTF-8, `length` bytes, negative for NUL-terminated) into the list of texts `list`
/// at `index` (`0` to its count). UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_list_insert_text(
    list: i64,
    index: i64,
    text: *const c_char,
    length: i64,
) -> FerroStatus {
    status(|| {
        // SAFETY: the caller passes a string as `ferro_set_str` takes it.
        let text = unsafe { crate::strings::borrowed(text, length) }?.to_owned();
        let list = texts(list)?;
        let index = position(index, list.count(), true)?;
        list.insert(index, text);
        Ok(())
    })
}

/// Removes `count` items of `list` from `index`: one remove notification. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_list_remove(list: i64, index: i64, count: i64) -> FerroStatus {
    status(|| {
        let list = self::list(list)?;
        let total = list.count();
        let start = position(index, total, true)?;
        let count = usize::try_from(count).ok().filter(|count| start + count <= total).ok_or_else(|| {
            Error::new(FERRO_INVALID_ARGUMENT, format!("{count} items from {index} are not in the list"))
        })?;
        if count > 0 {
            match list {
                KeysOrTexts::Keys(list) => list.remove_range(start, count),
                KeysOrTexts::Texts(list) => list.remove_range(start, count),
            }
        }
        Ok(())
    })
}

/// Replaces the key of the item `index` of the list of keys `list` with `key`: a replace
/// notification, and the control of the item is made again (or given back to the template). UI
/// thread only.
#[no_mangle]
pub extern "C" fn ferro_list_replace(list: i64, index: i64, key: i64) -> FerroStatus {
    status(|| {
        let list = keys(list)?;
        list.set(position(index, list.count(), false)?, key);
        Ok(())
    })
}

/// Replaces the text of the item `index` of the list of texts `list`. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_list_replace_text(
    list: i64,
    index: i64,
    text: *const c_char,
    length: i64,
) -> FerroStatus {
    status(|| {
        // SAFETY: the caller passes a string as `ferro_set_str` takes it.
        let text = unsafe { crate::strings::borrowed(text, length) }?.to_owned();
        let list = texts(list)?;
        list.set(position(index, list.count(), false)?, text);
        Ok(())
    })
}

/// Moves the item `from` of `list` to `to` (positions before the move): a move notification. UI
/// thread only.
#[no_mangle]
pub extern "C" fn ferro_list_move(list: i64, from: i64, to: i64) -> FerroStatus {
    status(|| {
        let list = self::list(list)?;
        let count = list.count();
        let (from, to) = (position(from, count, false)?, position(to, count, false)?);
        match list {
            KeysOrTexts::Keys(list) => list.move_item(from, to),
            KeysOrTexts::Texts(list) => list.move_item(from, to),
        }
        Ok(())
    })
}

/// Replaces every item of the list of keys `list` with the `count` keys at `keys`: a reset
/// notification (when the list had items) and an insert, for a change too large to describe. For a
/// list of texts, `keys` must be `NULL` with a `count` of `0`: the list is emptied. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_list_reset(list: i64, keys: *const i64, count: i64) -> FerroStatus {
    status(|| {
        // SAFETY: the caller passes `count` readable keys.
        let keys = unsafe { key_slice(keys, count) }?;
        match self::list(list)? {
            KeysOrTexts::Keys(list) => {
                if list.count() > 0 {
                    list.clear();
                }
                if !keys.is_empty() {
                    list.add_range(keys.iter().copied());
                }
            }
            KeysOrTexts::Texts(list) => {
                if !keys.is_empty() {
                    return Err(Error::new(FERRO_TYPE_MISMATCH, "a list of texts is reset to empty"));
                }
                list.clear();
            }
        }
        Ok(())
    })
}

// ---- items controls ----------------------------------------------------------------------------

fn items_control(object: FerroHandle) -> Result<Ref<ItemsControl>> {
    let object = handles::get(object)?;
    object.cast::<ItemsControl>().ok_or_else(|| {
        Error::new(FERRO_TYPE_MISMATCH, format!("a {} is not an items control", object.get_type().name()))
    })
}

/// Shows `list` in the items control `control` (`ItemsSource`: a list box, a combo box, a tree view,
/// any `ItemsControl`); `0` clears it. The control holds the list: its ID may be released. UI thread
/// only.
#[no_mangle]
pub extern "C" fn ferro_items_set_list(control: FerroHandle, list: i64) -> FerroStatus {
    status(|| {
        thread::check()?;
        let control = items_control(control)?;
        let source = match list {
            0 => None,
            list => Some(self::list(list)?.items_source()),
        };
        control.set_items_source(source);
        Ok(())
    })
}

/// The key of an item: the key of a list of keys, `-1` for anything else.
fn key_of(data: Option<&BoxedValue>) -> i64 {
    data.and_then(|data| {
        let value: &dyn AnyValue = &**data;
        value.downcast_ref::<i64>().copied()
    })
    .unwrap_or(-1)
}

/// A template whose controls the caller makes ([`ferro_items_set_template`]).
struct ForeignTemplate {
    build: unsafe extern "C" fn(i64, i64, FerroHandle) -> FerroHandle,
    children: Option<unsafe extern "C" fn(i64, i64) -> i64>,
    token: i64,
}

impl ForeignTemplate {
    /// Calls the callback for `key`, with `existing` given back for another item.
    fn make(&self, key: i64, existing: Option<Ref<Control>>) -> Option<Ref<Control>> {
        // The handle of the existing control: the one it has, else one made for the call.
        let (existing_handle, made) = match &existing {
            None => (0, false),
            Some(control) => {
                let object: &FerroObject = (**control).upcast();
                match handles::find(handles::address(object)) {
                    Some(handle) => (handle, false),
                    None => (handles::insert(object.to_ref()).ok()?, true),
                }
            }
        };
        // SAFETY: the caller gave a function of the `FerroTemplateFn` signature.
        let returned = unsafe { (self.build)(self.token, key, existing_handle) };
        let control = match returned {
            0 => None,
            handle => handles::get(handle).ok().and_then(|object| object.cast::<Control>()),
        };
        if returned != 0 && returned != existing_handle {
            // The template takes over the reference the callback returned.
            let _ = handles::release(returned);
        }
        if made {
            let _ = handles::release(existing_handle);
        }
        control
    }
}

impl ITemplateWithParam<Option<BoxedValue>, Option<Ref<Control>>> for ForeignTemplate {
    fn build(&self, param: &Option<BoxedValue>) -> Option<Ref<Control>> {
        self.make(key_of(param.as_ref()), None)
    }
}

impl IDataTemplate for ForeignTemplate {
    fn match_(&self, _data: Option<&BoxedValue>) -> bool {
        true
    }

    fn as_recycling_data_template(&self) -> Option<&dyn IRecyclingDataTemplate> {
        Some(self)
    }

    fn as_tree_data_template(&self) -> Option<&dyn ITreeDataTemplate> {
        self.children.is_some().then_some(self as &dyn ITreeDataTemplate)
    }
}

impl IRecyclingDataTemplate for ForeignTemplate {
    fn build_with_existing(&self, data: Option<&BoxedValue>, existing: Option<Ref<Control>>) -> Option<Ref<Control>> {
        self.make(key_of(data), existing)
    }
}

impl ITreeDataTemplate for ForeignTemplate {
    fn bind_children(
        &self,
        target: &FerroObject,
        target_property: &'static FerroProperty,
        item: &BoxedValue,
    ) -> Rc<dyn IDisposable> {
        let Some(children) = self.children else { return Disposable::empty() };
        // SAFETY: the caller gave a function of the `FerroChildrenFn` signature.
        let list = unsafe { children(self.token, key_of(Some(item))) };
        let source = match list {
            0 => None,
            list => match self::list(list) {
                Ok(list) => Some(list.items_source()),
                Err(error) => {
                    error.record();
                    None
                }
            },
        };
        target.set_current_value_untyped(target_property, &source);
        Disposable::empty()
    }
}

/// Sets the template of the items of `control`: `build(token, key, existing)` makes or updates the
/// control of an item (see [`FerroTemplateFn`]); it is called only for the items the control
/// shows, and a recycled control comes back with the key of its new item. With `children` (which
/// may be `NULL`) it is a tree template: `children(token, key)` gives the list of the children of
/// an item of a tree view. The callbacks run on the UI thread during layout: they create and set
/// controls and must not change the list being shown. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_items_set_template(
    control: FerroHandle,
    build: FerroTemplateFn,
    children: FerroChildrenFn,
    token: i64,
) -> FerroStatus {
    status(|| {
        thread::check()?;
        let build = build.ok_or_else(|| Error::new(FERRO_NULL_POINTER, "the build function is NULL"))?;
        let control = items_control(control)?;
        let template: Rc<dyn IDataTemplate> = Rc::new(ForeignTemplate { build, children, token });
        control.set_item_template(Some(template));
        Ok(())
    })
}

// ---- selection ---------------------------------------------------------------------------------

fn selection_of(control: FerroHandle) -> Result<Rc<dyn ferroui_controls::selection::ISelectionModel>> {
    thread::check()?;
    let object = handles::get(control)?;
    let selecting = object.cast::<SelectingItemsControl>().ok_or_else(|| {
        Error::new(FERRO_TYPE_MISMATCH, format!("a {} has no selection of items", object.get_type().name()))
    })?;
    Ok(selecting.selection())
}

fn index_argument(index: i64) -> Result<i32> {
    i32::try_from(index)
        .ok()
        .filter(|index| *index >= 0)
        .ok_or_else(|| Error::new(FERRO_INVALID_ARGUMENT, format!("{index} is not an index of an item")))
}

/// The number of selected items of the selecting items control `control` (a list box, a combo box),
/// or a negative status. The selection changes raise `SelectionChanged`. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_selection_count(control: FerroHandle) -> i64 {
    status_or_value(|| Ok(selection_of(control)?.count() as i64))
}

/// The index of the selected item `n` (`0` to [`ferro_selection_count`]) of `control`, in the
/// order of the indexes, or a negative status. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_selection_index(control: FerroHandle, n: i64) -> i64 {
    status_or_value(|| {
        let indexes = selection_of(control)?.selected_indexes();
        let n = usize::try_from(n).ok().filter(|n| *n < indexes.count()).ok_or_else(|| {
            Error::new(FERRO_INVALID_ARGUMENT, format!("{n} is not one of the {} selected items", indexes.count()))
        })?;
        Ok(i64::from(indexes.get(n)))
    })
}

/// Selects the item `index` of `control` (in a control of single selection, in place of the selected
/// one). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_selection_select(control: FerroHandle, index: i64) -> FerroStatus {
    status(|| {
        let index = index_argument(index)?;
        selection_of(control)?.select(index);
        Ok(())
    })
}

/// Deselects the item `index` of `control`. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_selection_deselect(control: FerroHandle, index: i64) -> FerroStatus {
    status(|| {
        let index = index_argument(index)?;
        selection_of(control)?.deselect(index);
        Ok(())
    })
}

/// Clears the selection of `control`. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_selection_clear(control: FerroHandle) -> FerroStatus {
    status(|| {
        selection_of(control)?.clear();
        Ok(())
    })
}

// ---- commands ----------------------------------------------------------------------------------

type Handlers = Rc<RefCell<Vec<(u64, Rc<dyn Fn()>)>>>;

/// A command whose execute and can-execute are C callbacks.
struct ForeignCommand {
    execute: unsafe extern "C" fn(i64, i64) -> i64,
    can_execute: Option<unsafe extern "C" fn(i64, i64) -> i64>,
    token: i64,
    /// The handlers of `CanExecuteChanged`, shared with the subscriptions that remove them.
    handlers: Handlers,
    next: Cell<u64>,
}

/// The parameter of a command as an integer: an integer value (or a text of one), else `0`.
fn parameter_of(parameter: Option<&BoxedValue>) -> i64 {
    parameter
        .and_then(|value| {
            let value: &dyn AnyValue = &**value;
            value
                .downcast_ref::<i64>()
                .copied()
                .or_else(|| value.downcast_ref::<i32>().map(|value| i64::from(*value)))
                .or_else(|| value.downcast_ref::<String>().and_then(|text| text.trim().parse().ok()))
        })
        .unwrap_or(0)
}

impl ICommand for ForeignCommand {
    fn can_execute(&self, parameter: Option<&BoxedValue>) -> bool {
        match self.can_execute {
            // SAFETY: the caller gave a function of the `FerroCommandFn` signature.
            Some(can_execute) => unsafe { can_execute(self.token, parameter_of(parameter)) != 0 },
            None => true,
        }
    }

    fn execute(&self, parameter: Option<&BoxedValue>) {
        // SAFETY: the caller gave a function of the `FerroCommandFn` signature.
        unsafe { (self.execute)(self.token, parameter_of(parameter)) };
    }

    fn can_execute_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        let key = self.next.get();
        self.next.set(key + 1);
        self.handlers.borrow_mut().push((key, handler));
        let handlers = Rc::downgrade(&self.handlers);
        Disposable::create(move || {
            if let Some(handlers) = handlers.upgrade() {
                handlers.borrow_mut().retain(|(k, _)| *k != key);
            }
        })
    }
}

#[derive(Default)]
struct Commands {
    next: i64,
    map: HashMap<i64, Rc<ForeignCommand>>,
}

ferroui_base::ferro_thread_local! {
    static COMMANDS: RefCell<Commands> = RefCell::new(Commands::default());
}

fn command(id: i64) -> Result<Rc<ForeignCommand>> {
    thread::check()?;
    COMMANDS
        .with_borrow(|commands| commands.map.get(&id).cloned())
        .ok_or_else(|| Error::new(FERRO_NOT_FOUND, format!("{id} is not a command (released, or never made)")))
}

/// Makes a command (`ICommand`) whose execute is `execute(token, parameter)` and whose can-execute
/// is `can_execute(token, parameter)` (`NULL`: it can always run); see [`FerroCommandFn`]. Returns
/// its positive ID for [`ferro_command_attach`], or a negative status. [`ferro_command_release`]
/// gives the ID back; the controls the command is attached to keep it. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_command_new(execute: FerroCommandFn, can_execute: FerroCommandFn, token: i64) -> i64 {
    status_or_value(|| {
        thread::check()?;
        let execute = execute.ok_or_else(|| Error::new(FERRO_NULL_POINTER, "the execute function is NULL"))?;
        let command = Rc::new(ForeignCommand {
            execute,
            can_execute,
            token,
            handlers: Rc::new(RefCell::new(Vec::new())),
            next: Cell::new(0),
        });
        Ok(COMMANDS.with_borrow_mut(|commands| {
            commands.next += 1;
            let id = commands.next;
            commands.map.insert(id, command);
            id
        }))
    })
}

/// Sets the command `command` as the value of `property` (a property ID: `Command` of a button, a
/// menu item, a hyperlink button, any property of the type `ICommand`) of `object`; `0` clears it.
/// The control then runs the command when it is invoked, and is enabled as its can-execute says.
/// UI thread only.
#[no_mangle]
pub extern "C" fn ferro_command_attach(object: FerroHandle, property: i64, command: i64) -> FerroStatus {
    status(|| {
        thread::check()?;
        let value: Option<Rc<dyn ICommand>> = match command {
            0 => None,
            command => Some(self::command(command)?),
        };
        let object = handles::get(object)?;
        let Property::Registered(property) = ids::property(object.get_type(), property)? else {
            return Err(Error::new(FERRO_TYPE_MISMATCH, "the property is not a registered property of type ICommand"));
        };
        if property.is_read_only() {
            return Err(Error::new(crate::FERRO_READ_ONLY, format!("the property {} is read-only", property.name())));
        }
        object.try_set_value_typed(property, value).map_err(|_| {
            Error::new(
                FERRO_TYPE_MISMATCH,
                format!(
                    "the property {} of type {} does not take a command",
                    property.name(),
                    property.property_type_name()
                ),
            )
        })
    })
}

/// Raises `CanExecuteChanged` of `command`: the controls it is attached to ask its can-execute
/// again. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_command_changed(command: i64) -> FerroStatus {
    status(|| {
        let command = self::command(command)?;
        // Copied out, so that a handler can subscribe or unsubscribe.
        let handlers: Vec<Rc<dyn Fn()>> =
            command.handlers.borrow().iter().map(|(_, handler)| handler.clone()).collect();
        for handler in handlers {
            handler();
        }
        Ok(())
    })
}

/// Releases the ID `command`; the controls it is attached to keep it. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_command_release(command: i64) -> FerroStatus {
    status(|| {
        thread::check()?;
        let removed = COMMANDS.with_borrow_mut(|commands| commands.map.remove(&command));
        drop(removed.ok_or_else(|| Error::new(FERRO_NOT_FOUND, format!("{command} is not a command")))?);
        Ok(())
    })
}
