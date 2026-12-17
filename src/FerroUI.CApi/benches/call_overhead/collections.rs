//! The cases of the lists of items controls (docs/c-abi.md, section 23; #2071), each list shown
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

const ONE_MILLION: usize = 1_000_000;

/// `collections/list: insert and remove 1,000,000 keys` (#2105): bulk columnar transfer of one
/// million row keys into a list backing a `ListBox`.
pub fn one_million_rows_bulk() -> Measured {
    let keys: Vec<i64> = (0..ONE_MILLION as i64).collect();
    let rust_list = FerroList::<i64>::new();
    let rust_box = ListBox::new();
    rust_box.set_items_source(Some(ItemsSource::from(Rc::new(rust_list.clone()))));
    let abi_list = ferro_list_new(FERRO_LIST_KEYS);
    assert!(abi_list > 0);
    // SAFETY: a NUL-terminated literal.
    let abi_box = ferro_create(unsafe { ferro_type_id(c"ListBox".as_ptr(), -1) });
    assert_eq!(ferro_items_set_list(abi_box, abi_list), FERRO_OK);

    let rust = measure_n(2, |_| {
        rust_list.insert_range(0, keys.iter().copied());
        rust_list.remove_range(0, keys.len());
    });
    let abi = measure_n(2, |_| {
        // SAFETY: `keys` is a contiguous slice of `ONE_MILLION` i64 keys.
        unsafe { ferro_list_insert(abi_list, 0, keys.as_ptr(), keys.len() as i64) };
        ferro_list_remove(abi_list, 0, keys.len() as i64);
    });
    assert_eq!(ferro_list_release(abi_list), FERRO_OK);
    assert_eq!(ferro_release(abi_box), FERRO_OK);
    Measured::Line { rust: Some(rust), abi }
}

/// `collections/list: read across 1,000,000 keys` (#2105): indexed key access in a one-million-row
/// list.
pub fn one_million_rows_read() -> Measured {
    let keys: Vec<i64> = (0..ONE_MILLION as i64).collect();
    let rust_list = FerroList::<i64>::new();
    rust_list.add_range(keys.iter().copied());
    let abi_list = ferro_list_new(FERRO_LIST_KEYS);
    assert!(abi_list > 0);
    // SAFETY: `keys` is a contiguous slice of `ONE_MILLION` i64 keys.
    assert_eq!(unsafe { ferro_list_insert(abi_list, 0, keys.as_ptr(), keys.len() as i64) }, FERRO_OK);

    let rust = measure(|i| {
        let idx = ((i as usize).wrapping_mul(2654435761)) % ONE_MILLION;
        std::hint::black_box(rust_list.get(idx));
    });
    let abi = measure(|i| {
        let idx = (((i as usize).wrapping_mul(2654435761)) % ONE_MILLION) as i64;
        std::hint::black_box(ferro_list_key(abi_list, idx));
    });
    assert_eq!(ferro_list_release(abi_list), FERRO_OK);
    Measured::Line { rust: Some(rust), abi }
}
