//! The function table and feature discovery (#2111): `ferro_get_api`, `ferro_api_features`.

use super::support::*;
use crate::*;

fn api() -> &'static FerroApi {
    let mut table = std::ptr::null();
    // SAFETY: a pointer to a local.
    assert_eq!(unsafe { ferro_get_api(FERRO_ABI_VERSION, &mut table) }, FERRO_OK, "{}", last_error());
    assert!(!table.is_null());
    // SAFETY: the table of the library lives for the process.
    unsafe { &*table }
}

#[test]
fn the_head_of_the_table_says_what_the_library_has() {
    let table = api();
    assert_eq!(table.size as usize, std::mem::size_of::<FerroApi>());
    assert_eq!(table.version, FERRO_ABI_VERSION);
    assert_eq!(table.fingerprint, ferro_api_fingerprint());
    assert_eq!(table.selection, ferro_selection_fingerprint());
    assert_eq!(table.features, ferro_api_features());
    assert_ne!(table.features & FERRO_FEATURE_API_TABLE, 0);
    assert_eq!(table.features & FERRO_FEATURE_VALUES != 0, cfg!(feature = "values"));
    assert_eq!(table.features & FERRO_FEATURE_TYPE_TABLES != 0, cfg!(feature = "type-tables"));
    assert_ne!(table.groups & FERRO_GROUP_FRAMES, 0, "the full library has every group");
    assert_ne!(table.groups & FERRO_GROUP_API, 0);
    assert_eq!(table.platform == FERRO_PLATFORM_MACOS, cfg!(target_os = "macos"));
    assert_eq!(table.platform == FERRO_PLATFORM_LINUX, cfg!(target_os = "linux"));
    // The entries follow the head, one pointer each.
    let head = std::mem::offset_of!(FerroApi, abi_version);
    assert_eq!(head, 48);
    assert_eq!(table.size as usize, head + table.count as usize * std::mem::size_of::<usize>());
    // The same table every time, from any thread.
    assert!(std::ptr::eq(
        table,
        std::thread::spawn(|| api() as *const FerroApi as usize).join().unwrap() as *const FerroApi
    ));
}

#[test]
fn every_call_the_library_has_is_an_entry() {
    let table = api();
    assert!(table.abi_version.is_some());
    assert!(table.create.is_some());
    assert!(table.set_f64.is_some());
    assert!(table.frame_commit.is_some());
    assert!(table.signal_new.is_some());
    assert!(table.class_register.is_some());
    assert!(table.api_features.is_some());
    assert_eq!(table.set_values.is_some(), cfg!(feature = "values"));
    // SAFETY: entries of the table have the signatures of the calls.
    unsafe {
        assert_eq!((table.abi_version.unwrap())(), FERRO_ABI_VERSION);
        assert_eq!((table.api_fingerprint.unwrap())(), ferro_api_fingerprint());
    }
}

#[test]
fn calls_through_the_table_are_the_calls() {
    let table = api();
    ui(move || {
        // SAFETY: entries of the table have the signatures of the calls; the strings are literals.
        unsafe {
            let text_block = (table.type_id.unwrap())(c"TextBlock".as_ptr(), -1);
            let font_size = (table.property_id.unwrap())(c"FontSize".as_ptr(), -1);
            let handle = (table.create.unwrap())(text_block);
            assert_ne!(handle, 0, "{}", last_error());
            assert_eq!((table.set_f64.unwrap())(handle, font_size, 17.0), FERRO_OK);
            assert_eq!(get_f64(handle, "FontSize"), Ok(17.0));
            assert_eq!((table.release.unwrap())(handle), FERRO_OK);
        }
    });
}

#[test]
fn another_version_of_the_abi_is_refused() {
    let mut table = std::ptr::null();
    // SAFETY: a pointer to a local, and NULL, which is refused.
    unsafe {
        assert_eq!(ferro_get_api(FERRO_ABI_VERSION + 1, &mut table), FERRO_NOT_SUPPORTED);
        assert!(table.is_null(), "nothing is written");
        assert_eq!(ferro_get_api(FERRO_ABI_VERSION, std::ptr::null_mut()), FERRO_NULL_POINTER);
    }
}
