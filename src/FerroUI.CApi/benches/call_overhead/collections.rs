//! The cases of the lists of items controls (docs/c-abi.md, section 22; #2071), each list shown
//! by a list box: an insert of 1000 keys and the remove of them (two notifications) against the
//! same on the framework's list, and the replace of one key against `FerroList::set`.

use crate::harness::{measure, measure_n, Measured};
use ferroui_base::collections::FerroList;
use ferroui_capi::*;
use ferroui_controls::{ItemsSource, ListBox};
use std::rc::Rc;

/// A list of 1000 keys shown by a list box, through the ABI and in Rust.
struct Lists {
    keys: Vec<i64>,
    rust: FerroList<i64>,
    _rust_box: ferroui_base::Ref<ListBox>,
    list: i64,
    abi_box: FerroHandle,
}

impl Lists {
    fn new() -> Self {
        let keys: Vec<i64> = (0..1000).collect();
        let rust = FerroList::<i64>::new();
        let rust_box = ListBox::new();
        rust_box.set_items_source(Some(ItemsSource::from(Rc::new(rust.clone()))));
        let list = ferro_list_new(FERRO_LIST_KEYS);
        assert!(list > 0);
        // SAFETY: a NUL-terminated literal.
        let abi_box = ferro_create(unsafe { ferro_type_id(c"ListBox".as_ptr(), -1) });
        assert_eq!(ferro_items_set_list(abi_box, list), FERRO_OK);
        Lists { keys, rust, _rust_box: rust_box, list, abi_box }
    }
}

impl Drop for Lists {
    fn drop(&mut self) {
        assert_eq!(ferro_list_release(self.list), FERRO_OK);
        assert_eq!(ferro_release(self.abi_box), FERRO_OK);
    }
}

/// `collections/list: insert and remove 1000 keys`.
pub fn bulk_update() -> Measured {
    let lists = Lists::new();
    let rust = measure_n(1_000, |_| {
        lists.rust.insert_range(0, lists.keys.iter().copied());
        lists.rust.remove_range(0, lists.keys.len());
    });
    let abi = measure_n(1_000, |_| {
        // SAFETY: a slice and its length.
        unsafe { ferro_list_insert(lists.list, 0, lists.keys.as_ptr(), lists.keys.len() as i64) };
        ferro_list_remove(lists.list, 0, lists.keys.len() as i64);
    });
    Measured::Line { rust: Some(rust), abi }
}

/// `collections/list: replace one key`.
pub fn replace_one() -> Measured {
    let lists = Lists::new();
    lists.rust.add_range(lists.keys.iter().copied());
    // SAFETY: a slice and its length.
    unsafe { ferro_list_insert(lists.list, 0, lists.keys.as_ptr(), lists.keys.len() as i64) };
    let rust = measure(|i| lists.rust.set(500, i64::from(i & 1)));
    let abi = measure(|i| {
        ferro_list_replace(lists.list, 500, i64::from(i & 1));
    });
    Measured::Line { rust: Some(rust), abi }
}
