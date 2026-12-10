//! Collections, items sources and commands (#2071): lists of keys and texts with their change
//! notifications, items controls fed from them, templates (made, recycled, and tree templates),
//! selection, and commands.

use super::support::*;
use crate::handles;
use crate::*;
use ferroui_base::reactive::IDisposable;
use ferroui_base::{FerroObject, Ref, Upcast};
use ferroui_controls::templates::ITemplateWithParam;
use ferroui_controls::{box_item, Button, ItemsControl};
use std::cell::Cell;
use std::ffi::CStr;
use std::rc::Rc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Mutex;

/// The tests share the counters below: one at a time.
static COLLECTION_TESTS: Mutex<()> = Mutex::new(());

fn serial() -> std::sync::MutexGuard<'static, ()> {
    COLLECTION_TESTS.lock().unwrap_or_else(|error| error.into_inner())
}

fn insert(list: i64, index: i64, keys: &[i64]) -> FerroStatus {
    // SAFETY: a slice and its length.
    unsafe { ferro_list_insert(list, index, keys.as_ptr(), keys.len() as i64) }
}

fn keys_of(list: i64) -> Vec<i64> {
    (0..ferro_list_count(list)).map(|index| ferro_list_key(list, index)).collect()
}

fn text_at(list: i64, index: i64) -> String {
    // SAFETY: never NULL, NUL-terminated.
    unsafe { CStr::from_ptr(ferro_list_text(list, index)) }.to_string_lossy().into_owned()
}

fn items_of(control: FerroHandle) -> Ref<ItemsControl> {
    handles::get(control).unwrap().cast::<ItemsControl>().unwrap()
}

#[test]
fn a_list_of_keys_changes_and_notifies_its_controls() {
    let _serial = serial();
    ui(|| {
        let list = ferro_list_new(FERRO_LIST_KEYS);
        assert!(list > 0, "{}", last_error());
        assert_eq!(insert(list, 0, &[10, 20, 30]), FERRO_OK);
        assert_eq!(keys_of(list), [10, 20, 30]);
        let box_ = create("ListBox");
        assert_eq!(ferro_items_set_list(box_, list), FERRO_OK);
        let control = items_of(box_);
        assert_eq!(control.items_view().count(), 3);

        // Each change reaches the control.
        assert_eq!(ferro_list_insert_key(list, 3, 40), FERRO_OK);
        assert_eq!(control.items_view().count(), 4);
        assert_eq!(ferro_list_remove(list, 0, 2), FERRO_OK);
        assert_eq!(keys_of(list), [30, 40]);
        assert_eq!(control.items_view().count(), 2);
        assert_eq!(ferro_list_replace(list, 1, 41), FERRO_OK);
        assert_eq!(ferro_list_move(list, 1, 0), FERRO_OK);
        assert_eq!(keys_of(list), [41, 30]);
        // SAFETY: a slice and its length.
        assert_eq!(unsafe { ferro_list_reset(list, [7i64, 8, 9].as_ptr(), 3) }, FERRO_OK);
        assert_eq!(keys_of(list), [7, 8, 9]);
        assert_eq!(control.items_view().count(), 3);

        // Checked positions and kinds.
        assert_eq!(insert(list, 5, &[1]), FERRO_INVALID_ARGUMENT);
        assert_eq!(ferro_list_remove(list, 2, 2), FERRO_INVALID_ARGUMENT);
        assert_eq!(ferro_list_move(list, 0, 3), FERRO_INVALID_ARGUMENT);
        assert_eq!(ferro_list_key(list, 3), 0);
        assert_eq!(ferro_last_error_code(), FERRO_INVALID_ARGUMENT);
        // SAFETY: a NUL-terminated literal.
        assert_eq!(unsafe { ferro_list_insert_text(list, 0, c"x".as_ptr(), -1) }, FERRO_TYPE_MISMATCH);
        assert_eq!(ferro_list_new(7), i64::from(FERRO_INVALID_ARGUMENT));

        // The control keeps the list after its ID is released.
        assert_eq!(ferro_list_release(list), FERRO_OK);
        assert_eq!(ferro_list_count(list), i64::from(FERRO_NOT_FOUND));
        assert_eq!(control.items_view().count(), 3);
        assert_eq!(ferro_items_set_list(box_, 0), FERRO_OK);
        assert!(control.items_source().is_none());
        assert_eq!(ferro_items_set_list(create("Button"), 0), FERRO_TYPE_MISMATCH);
        assert_eq!(ferro_release(box_), FERRO_OK);
    });
}

#[test]
fn a_list_of_texts_shows_its_texts() {
    let _serial = serial();
    ui(|| {
        let list = ferro_list_new(FERRO_LIST_TEXT);
        for (index, text) in ["red", "green", "blue"].iter().enumerate() {
            // SAFETY: a pointer and the length of a Rust string.
            let code = unsafe { ferro_list_insert_text(list, index as i64, text.as_ptr().cast(), text.len() as i64) };
            assert_eq!(code, FERRO_OK);
        }
        // SAFETY: a NUL-terminated literal.
        assert_eq!(unsafe { ferro_list_replace_text(list, 1, c"lime".as_ptr(), -1) }, FERRO_OK);
        assert_eq!((0..3).map(|index| text_at(list, index)).collect::<Vec<_>>(), ["red", "lime", "blue"]);
        let combo = create("ComboBox");
        assert_eq!(ferro_items_set_list(combo, list), FERRO_OK);
        let source = items_of(combo).items_source().unwrap();
        assert_eq!(source.count(), 3);
        assert_eq!(ferroui_controls::unbox_item::<String>(&source.get_at(2)).as_deref(), Some("blue"));
        assert_eq!(insert(list, 0, &[1]), FERRO_TYPE_MISMATCH);
        // SAFETY: NULL keys with a count of 0.
        assert_eq!(unsafe { ferro_list_reset(list, std::ptr::null(), 0) }, FERRO_OK);
        assert_eq!(source.count(), 0);
        assert_eq!(ferro_list_release(list), FERRO_OK);
        assert_eq!(ferro_release(combo), FERRO_OK);
    });
}

static BUILT: AtomicI64 = AtomicI64::new(0);
static LAST_KEY: AtomicI64 = AtomicI64::new(0);
static LAST_EXISTING: AtomicI64 = AtomicI64::new(0);
static CHILDREN: AtomicI64 = AtomicI64::new(0);

/// Makes a text block for an item, or updates the one given back.
unsafe extern "C" fn build_row(token: i64, key: i64, existing: FerroHandle) -> FerroHandle {
    assert_eq!(token, 99);
    BUILT.fetch_add(1, Ordering::SeqCst);
    LAST_KEY.store(key, Ordering::SeqCst);
    LAST_EXISTING.store(existing as i64, Ordering::SeqCst);
    let row = if existing != 0 { existing } else { ferro_create(ferro_type_id(c"TextBlock".as_ptr(), -1)) };
    let text = format!("row {key}");
    // SAFETY: a pointer and the length of a Rust string.
    unsafe { ferro_set_str(row, ferro_property_id(c"Text".as_ptr(), -1), text.as_ptr().cast(), text.len() as i64) };
    row
}

/// The children of an item: the list of keys given as the token of the tree template.
unsafe extern "C" fn children_of(_token: i64, key: i64) -> i64 {
    if key == 1 {
        CHILDREN.load(Ordering::SeqCst)
    } else {
        0
    }
}

#[test]
fn a_template_makes_and_recycles_the_controls_of_items() {
    let _serial = serial();
    ui(|| {
        BUILT.store(0, Ordering::SeqCst);
        let box_ = create("ListBox");
        assert_eq!(ferro_items_set_template(box_, Some(build_row), None, 99), FERRO_OK);
        let template = items_of(box_).item_template().expect("the template is set");
        assert!(template.as_tree_data_template().is_none(), "no children: not a tree template");

        let made = template.build(&box_item(&5i64)).expect("a control");
        assert_eq!(BUILT.load(Ordering::SeqCst), 1);
        assert_eq!(LAST_KEY.load(Ordering::SeqCst), 5);
        assert_eq!(LAST_EXISTING.load(Ordering::SeqCst), 0);
        let object: &FerroObject = (*made).upcast();
        let handle = handles::handle_of(object.to_ref()).unwrap();
        assert_eq!(get_str(handle, "Text").as_deref(), Ok("row 5"));

        // Recycled for another item: the same control, updated.
        let recycling = template.as_recycling_data_template().unwrap();
        let again = recycling.build_with_existing(box_item(&6i64).as_ref(), Some(made.clone())).unwrap();
        assert!(again.ptr_eq(&made));
        assert_eq!(LAST_KEY.load(Ordering::SeqCst), 6);
        assert_eq!(LAST_EXISTING.load(Ordering::SeqCst), handle as i64, "the handle the control has");
        assert_eq!(get_str(handle, "Text").as_deref(), Ok("row 6"));
        assert_eq!(ferro_release(handle), FERRO_OK);

        assert_eq!(ferro_items_set_template(box_, None, None, 0), FERRO_NULL_POINTER);
        assert_eq!(ferro_release(box_), FERRO_OK);
    });
}

#[test]
fn a_tree_template_gives_each_item_its_children() {
    let _serial = serial();
    ui(|| {
        let children = ferro_list_new(FERRO_LIST_KEYS);
        assert_eq!(insert(children, 0, &[11, 12]), FERRO_OK);
        CHILDREN.store(children, Ordering::SeqCst);
        let tree = create("TreeView");
        assert_eq!(ferro_items_set_template(tree, Some(build_row), Some(children_of), 99), FERRO_OK);
        let template = items_of(tree).item_template().unwrap();
        let tree_template = template.as_tree_data_template().expect("a tree template");

        let handle = create("TreeViewItem");
        let item: Ref<ItemsControl> = items_of(handle);
        let target: &FerroObject = (*item).upcast();
        let _ = tree_template.bind_children(
            target,
            ItemsControl::items_source_property().as_property(),
            &box_item(&1i64).unwrap(),
        );
        let source = item.items_source().expect("the children of item 1");
        assert_eq!(source.count(), 2);
        let _ = tree_template.bind_children(
            target,
            ItemsControl::items_source_property().as_property(),
            &box_item(&2i64).unwrap(),
        );
        assert!(item.items_source().is_none(), "item 2 has no children");

        // The item holds the list: the caller may release its ID.
        assert_eq!(ferro_list_release(children), FERRO_OK);
        assert_eq!(ferro_release(handle), FERRO_OK);
        assert_eq!(ferro_release(tree), FERRO_OK);
    });
}

#[test]
fn the_selection_is_read_and_changed_by_index() {
    let _serial = serial();
    ui(|| {
        let list = ferro_list_new(FERRO_LIST_KEYS);
        assert_eq!(insert(list, 0, &[100, 200, 300]), FERRO_OK);
        let box_ = create("ListBox");
        assert_eq!(set_str(box_, "SelectionMode", "Multiple"), FERRO_OK, "{}", last_error());
        assert_eq!(ferro_items_set_list(box_, list), FERRO_OK);
        assert_eq!(ferro_selection_count(box_), 0);
        assert_eq!(ferro_selection_select(box_, 2), FERRO_OK);
        assert_eq!(ferro_selection_select(box_, 0), FERRO_OK);
        assert_eq!(ferro_selection_count(box_), 2);
        assert_eq!(ferro_selection_index(box_, 0), 0);
        assert_eq!(ferro_selection_index(box_, 1), 2);
        assert_eq!(ferro_list_key(list, ferro_selection_index(box_, 1)), 300);
        assert_eq!(ferro_selection_index(box_, 2), i64::from(FERRO_INVALID_ARGUMENT));
        assert_eq!(ferro_selection_deselect(box_, 0), FERRO_OK);
        assert_eq!(get_i64(box_, "SelectedIndex"), Ok(2));
        assert_eq!(ferro_selection_clear(box_), FERRO_OK);
        assert_eq!(ferro_selection_count(box_), 0);
        assert_eq!(ferro_selection_select(box_, -1), FERRO_INVALID_ARGUMENT);
        let button = create("Button");
        assert_eq!(ferro_selection_count(button), i64::from(FERRO_TYPE_MISMATCH));
        for handle in [box_, button] {
            assert_eq!(ferro_release(handle), FERRO_OK);
        }
        assert_eq!(ferro_list_release(list), FERRO_OK);
    });
}

static EXECUTED: AtomicI64 = AtomicI64::new(0);
static CAN: AtomicI64 = AtomicI64::new(0);

unsafe extern "C" fn execute(token: i64, parameter: i64) -> i64 {
    EXECUTED.store(token * 1000 + parameter, Ordering::SeqCst);
    0
}

unsafe extern "C" fn can_execute(_token: i64, parameter: i64) -> i64 {
    CAN.load(Ordering::SeqCst) + parameter
}

#[test]
fn a_command_runs_c_callbacks() {
    let _serial = serial();
    ui(|| {
        EXECUTED.store(0, Ordering::SeqCst);
        CAN.store(0, Ordering::SeqCst);
        let command = ferro_command_new(Some(execute), Some(can_execute), 4);
        assert!(command > 0, "{}", last_error());
        let button = create("Button");
        assert_eq!(ferro_command_attach(button, property_id("Command"), command), FERRO_OK, "{}", last_error());
        let attached = handles::get(button).unwrap().cast::<Button>().unwrap().command().expect("the command is set");

        attached.execute(box_item(&7i64).as_ref());
        assert_eq!(EXECUTED.load(Ordering::SeqCst), 4007);
        assert!(!attached.can_execute(None));
        assert!(attached.can_execute(box_item(&1i64).as_ref()));

        // CanExecuteChanged reaches the handlers until their subscription goes.
        let calls = Rc::new(Cell::new(0));
        let seen = calls.clone();
        let subscription = attached.can_execute_changed(Rc::new(move || seen.set(seen.get() + 1)));
        CAN.store(1, Ordering::SeqCst);
        assert_eq!(ferro_command_changed(command), FERRO_OK);
        assert_eq!(calls.get(), 1);
        assert!(attached.can_execute(None));
        subscription.dispose();
        assert_eq!(ferro_command_changed(command), FERRO_OK);
        assert_eq!(calls.get(), 1);

        // Released: the button keeps it; the ID is gone.
        assert_eq!(ferro_command_release(command), FERRO_OK);
        assert_eq!(ferro_command_changed(command), FERRO_NOT_FOUND);
        attached.execute(None);
        assert_eq!(EXECUTED.load(Ordering::SeqCst), 4000);
        assert_eq!(ferro_command_attach(button, property_id("Command"), 0), FERRO_OK);
        assert_eq!(ferro_command_attach(button, property_id("Content"), command), FERRO_NOT_FOUND);
        assert_eq!(ferro_command_new(None, None, 0), i64::from(FERRO_NULL_POINTER));
        assert_eq!(ferro_release(button), FERRO_OK);
    });
}
